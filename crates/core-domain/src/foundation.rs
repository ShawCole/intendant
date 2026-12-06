//! Foundational value types for the domain core: identifiers, time,
//! entropy, error classes, and text normalisation rules.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// A stable, opaque identifier. Identifiers are type-scoped by the
/// records that carry them: a membership identifier is never valid
/// where a workspace identifier is required.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Id(pub u128);

/// Identifiers serialise as their hex string, never as a number:
/// a full-width identifier exceeds the range JSON numbers carry,
/// and the hex form is the identifier's public representation on
/// every surface already.
impl Serialize for Id {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_hex())
    }
}

impl<'de> Deserialize<'de> for Id {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Id, D::Error> {
        let text = String::deserialize(deserializer)?;
        Id::parse(&text).ok_or_else(|| serde::de::Error::custom("malformed identifier"))
    }
}

impl Id {
    pub fn from_entropy(entropy: &dyn Entropy) -> Id {
        let mut buf = [0u8; 16];
        entropy.fill(&mut buf);
        Id(u128::from_be_bytes(buf))
    }
    /// Deterministic identifier from a counter, for tests.
    pub fn from_counter(n: u128) -> Id {
        Id(0xC0FFEE00_00000000_00000000_00000000u128 | n)
    }
    pub fn to_hex(&self) -> String {
        format!("{:032x}", self.0)
    }
    pub fn parse(text: &str) -> Option<Id> {
        u128::from_str_radix(text.trim(), 16).ok().map(Id)
    }
}

impl std::fmt::Display for Id {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.to_hex())
    }
}

/// Wall-clock time source, injected so tests control time.
pub trait Clock: Send + Sync {
    /// Milliseconds since the Unix epoch.
    fn now_millis(&self) -> i64;
}

/// The production clock.
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_millis(&self) -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0)
    }
}

/// A manually advanced clock for tests.
pub struct TestClock {
    now: AtomicU64,
}

impl TestClock {
    pub fn new(start_millis: i64) -> Self {
        TestClock {
            now: AtomicU64::new(start_millis as u64),
        }
    }
    pub fn advance(&self, millis: i64) {
        self.now.fetch_add(millis as u64, Ordering::SeqCst);
    }
    pub fn set(&self, millis: i64) {
        self.now.store(millis as u64, Ordering::SeqCst);
    }
}

impl Clock for TestClock {
    fn now_millis(&self) -> i64 {
        self.now.load(Ordering::SeqCst) as i64
    }
}

/// Randomness source, injected so tests are deterministic.
pub trait Entropy: Send + Sync {
    fn fill(&self, buf: &mut [u8]);
}

/// Production entropy: reads from the operating system's random device,
/// with a time-and-counter fallback so a failure degrades rather than
/// panics.
pub struct SystemEntropy {
    counter: AtomicU64,
}

impl SystemEntropy {
    pub fn new() -> Self {
        SystemEntropy {
            counter: AtomicU64::new(0x9E3779B97F4A7C15),
        }
    }
}

impl Default for SystemEntropy {
    fn default() -> Self {
        Self::new()
    }
}

impl Entropy for SystemEntropy {
    fn fill(&self, buf: &mut [u8]) {
        use std::io::Read;
        if let Ok(mut file) = std::fs::File::open("/dev/urandom") {
            if file.read_exact(buf).is_ok() {
                return;
            }
        }
        // Fallback: xorshift seeded from time and an atomic counter.
        let mut state = (SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x12345678))
            ^ self.counter.fetch_add(0x9E3779B97F4A7C15, Ordering::SeqCst);
        for chunk in buf.chunks_mut(8) {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let bytes = state.to_be_bytes();
            chunk.copy_from_slice(&bytes[..chunk.len()]);
        }
    }
}

/// Deterministic entropy for tests: a seeded xorshift stream.
pub struct TestEntropy {
    state: AtomicU64,
}

impl TestEntropy {
    pub fn new(seed: u64) -> Self {
        TestEntropy {
            state: AtomicU64::new(seed | 1),
        }
    }
}

impl Entropy for TestEntropy {
    fn fill(&self, buf: &mut [u8]) {
        for chunk in buf.chunks_mut(8) {
            let mut state = self.state.load(Ordering::SeqCst);
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            self.state.store(state, Ordering::SeqCst);
            let bytes = state.to_be_bytes();
            chunk.copy_from_slice(&bytes[..chunk.len()]);
        }
    }
}

/// SHA-256 of arbitrary bytes, hex encoded.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for byte in digest.iter() {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

/// A fresh bearer token: 32 bytes of entropy, hex encoded (256 bits,
/// above the 128-bit floor the specification sets for credentials).
pub fn new_token(entropy: &dyn Entropy) -> String {
    let mut buf = [0u8; 32];
    entropy.fill(&mut buf);
    let mut out = String::with_capacity(64);
    for byte in buf.iter() {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

/// Address normalisation: surrounding whitespace is dropped and the
/// address is case-folded, so an address entered with an upper-case
/// domain resolves to the same account as its lower-case form.
pub fn normalise_email(raw: &str) -> String {
    raw.trim().to_lowercase()
}

/// Validate an email address for account and invitation use. The
/// specification caps addresses at 254 characters with no truncation.
pub fn validate_email(raw: &str) -> Result<String, DomainError> {
    let trimmed = raw.trim();
    if trimmed.chars().count() > 254 {
        return Err(DomainError::validation(
            "email address exceeds 254 characters",
        ));
    }
    let normalised = normalise_email(trimmed);
    let parts: Vec<&str> = normalised.split('@').collect();
    if parts.len() != 2 || parts[0].is_empty() || parts[1].is_empty() || normalised.contains(' ') {
        return Err(DomainError::validation("email address is malformed"));
    }
    Ok(normalised)
}

/// The domain part of a normalised address.
pub fn email_domain(normalised: &str) -> &str {
    normalised.rsplit('@').next().unwrap_or("")
}

/// Validate a human-facing name (display name, workspace name, and kin):
/// after trimming it must hold between 1 and 100 characters; a
/// whitespace-only name is rejected, never stored.
pub fn validate_name(raw: &str, what: &str) -> Result<String, DomainError> {
    let trimmed = raw.trim();
    let count = trimmed.chars().count();
    if count == 0 {
        return Err(DomainError::validation(format!("{what} must not be empty")));
    }
    if count > 100 {
        return Err(DomainError::validation(format!(
            "{what} exceeds 100 characters"
        )));
    }
    Ok(trimmed.to_string())
}

/// Error classes for the domain. The classes mirror the error behaviour
/// the specification's observation record establishes: validation,
/// unauthorised (including insufficient role), not found (which is also
/// the answer for records the actor may not see), unprocessable bodies,
/// re-authentication required, rate limited, and conflict for terminal
/// or duplicate state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DomainError {
    Validation(String),
    Unauthorised(String),
    NotFound(String),
    Unprocessable(String),
    ReauthRequired(String),
    RateLimited(String),
    Conflict(String),
    ServiceUnavailable(String),
}

impl DomainError {
    pub fn validation(msg: impl Into<String>) -> Self {
        DomainError::Validation(msg.into())
    }
    pub fn unauthorised(msg: impl Into<String>) -> Self {
        DomainError::Unauthorised(msg.into())
    }
    pub fn not_found(msg: impl Into<String>) -> Self {
        DomainError::NotFound(msg.into())
    }
    pub fn conflict(msg: impl Into<String>) -> Self {
        DomainError::Conflict(msg.into())
    }
    /// A stable machine-readable class name for the wire.
    pub fn class(&self) -> &'static str {
        match self {
            DomainError::Validation(_) => "validation",
            DomainError::Unauthorised(_) => "unauthorised",
            DomainError::NotFound(_) => "not_found",
            DomainError::Unprocessable(_) => "unprocessable",
            DomainError::ReauthRequired(_) => "reauth_required",
            DomainError::RateLimited(_) => "rate_limited",
            DomainError::Conflict(_) => "conflict",
            DomainError::ServiceUnavailable(_) => "service_unavailable",
        }
    }
    pub fn message(&self) -> &str {
        match self {
            DomainError::Validation(m)
            | DomainError::Unauthorised(m)
            | DomainError::NotFound(m)
            | DomainError::Unprocessable(m)
            | DomainError::ReauthRequired(m)
            | DomainError::RateLimited(m)
            | DomainError::Conflict(m)
            | DomainError::ServiceUnavailable(m) => m,
        }
    }
}

impl std::fmt::Display for DomainError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.class(), self.message())
    }
}

impl std::error::Error for DomainError {}

impl From<intendant_core_store::StoreError> for DomainError {
    fn from(err: intendant_core_store::StoreError) -> Self {
        DomainError::ServiceUnavailable(err.to_string())
    }
}

pub type DomainResult<T> = Result<T, DomainError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn email_normalisation_folds_case_and_space() {
        assert_eq!(
            validate_email("  Person@Example.COM ").unwrap(),
            "person@example.com"
        );
    }

    #[test]
    fn email_over_254_chars_is_rejected_not_truncated() {
        let long = format!("{}@example.com", "a".repeat(250));
        assert!(validate_email(&long).is_err());
    }

    #[test]
    fn whitespace_only_name_is_rejected() {
        assert!(validate_name("   ", "display name").is_err());
        assert_eq!(validate_name("  Ada  ", "display name").unwrap(), "Ada");
    }

    #[test]
    fn tokens_carry_at_least_128_bits() {
        let entropy = TestEntropy::new(7);
        let token = new_token(&entropy);
        assert_eq!(token.len(), 64);
    }
}
