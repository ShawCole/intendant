//! The real provider adapter behind the WP14 port
//! (Phase E, item 32): mail over IMAP4rev1 for reading
//! and SMTP for sending, hand-rolled over a TLS stream
//! (rustls; no system OpenSSL in this environment),
//! in the same std-networking style as the rest of the
//! server. The simulated provider remains wired for
//! connections whose provider is not "imap"; this
//! dispatcher routes per connection.
//!
//! Credentials never touch the database: a connection's
//! credential_ref names an environment prefix —
//! IMAP_<REF>_HOST, _PORT, _TLS, _USER, _PASS and the
//! SMTP_<REF>_HOST/_PORT companions — read from the
//! server process environment when a sync or a send
//! runs. <REF> is the credential_ref uppercased.
//!
//! Scope of this adapter, stated plainly: one folder per
//! stream (the stream's external_object_id is the IMAP
//! folder name), text bodies preferred (the first
//! text/plain part of a multipart message), attachments
//! not ingested (the payload carries none), address
//! lists split on commas with addr-spec extraction.
//! Checkpoints are "{uidvalidity}:{highest uid}".

use intendant_core_domain::syncprov::{
    BackfillPage, ProviderChange, ProviderConnection, ProviderPort, SimulatedProvider,
    SubmitOutcome, SyncStream,
};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::sync::Arc;
use std::time::Duration;

const PAGE_SIZE: usize = 50;
const IO_TIMEOUT: Duration = Duration::from_secs(30);

// ------------------------------------------------------------ config

struct MailServerConfig {
    imap_host: String,
    imap_port: u16,
    smtp_host: String,
    smtp_port: u16,
    tls: bool,
    user: String,
    pass: String,
}

fn env_of(prefix: &str, key: &str) -> Option<String> {
    std::env::var(format!("{prefix}_{key}"))
        .ok()
        .filter(|v| !v.is_empty())
}

fn config_for(connection: &ProviderConnection) -> Result<MailServerConfig, String> {
    let reference = connection
        .credential_ref
        .clone()
        .ok_or_else(|| "connection has no credential_ref".to_string())?;
    let prefix = format!("IMAP_{}", reference.to_uppercase().replace('-', "_"));
    let smtp_prefix = format!("SMTP_{}", reference.to_uppercase().replace('-', "_"));
    let tls = env_of(&prefix, "TLS").map(|v| v != "off").unwrap_or(true);
    let imap_host = env_of(&prefix, "HOST").ok_or_else(|| format!("{prefix}_HOST is not set"))?;
    Ok(MailServerConfig {
        imap_port: env_of(&prefix, "PORT")
            .and_then(|v| v.parse().ok())
            .unwrap_or(if tls { 993 } else { 143 }),
        smtp_host: env_of(&smtp_prefix, "HOST").unwrap_or_else(|| imap_host.clone()),
        smtp_port: env_of(&smtp_prefix, "PORT")
            .and_then(|v| v.parse().ok())
            .unwrap_or(if tls { 465 } else { 25 }),
        imap_host,
        tls,
        user: env_of(&prefix, "USER").unwrap_or_else(|| connection.external_account.clone()),
        pass: env_of(&prefix, "PASS").ok_or_else(|| format!("{prefix}_PASS is not set"))?,
    })
}

// ------------------------------------------------------------ transport

pub(crate) trait ReadWrite: Read + Write {}
impl<T: Read + Write> ReadWrite for T {}

// rustls marks ring's default_provider deprecated over
// post-quantum key exchange support; ring remains the
// provider this build audits and ships.
#[allow(deprecated)]
/// connect() with a caller-set read timeout, for the
/// fleet runner: a seat may think for minutes, where
/// the mail protocols answer in seconds.
pub(crate) fn connect_with_read_timeout(
    host: &str,
    port: u16,
    tls: bool,
    read_timeout_secs: u64,
) -> Result<Box<dyn ReadWrite>, String> {
    let tcp =
        TcpStream::connect((host, port)).map_err(|e| format!("connect {host}:{port}: {e}"))?;
    tcp.set_read_timeout(Some(std::time::Duration::from_secs(read_timeout_secs)))
        .ok();
    tcp.set_write_timeout(Some(IO_TIMEOUT)).ok();
    if !tls {
        return Ok(Box::new(tcp));
    }
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let config = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .map_err(|e| format!("tls setup: {e}"))?
    .with_root_certificates(roots)
    .with_no_client_auth();
    let server_name = rustls::pki_types::ServerName::try_from(host.to_string())
        .map_err(|_| format!("invalid server name {host}"))?;
    let conn = rustls::ClientConnection::new(Arc::new(config), server_name)
        .map_err(|e| format!("tls setup: {e}"))?;
    Ok(Box::new(rustls::StreamOwned::new(conn, tcp)))
}

#[allow(deprecated)]
pub(crate) fn connect(host: &str, port: u16, tls: bool) -> Result<Box<dyn ReadWrite>, String> {
    let tcp =
        TcpStream::connect((host, port)).map_err(|e| format!("connect {host}:{port}: {e}"))?;
    tcp.set_read_timeout(Some(IO_TIMEOUT)).ok();
    tcp.set_write_timeout(Some(IO_TIMEOUT)).ok();
    if !tls {
        return Ok(Box::new(tcp));
    }
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let config = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .map_err(|e| format!("tls setup: {e}"))?
    .with_root_certificates(roots)
    .with_no_client_auth();
    let server_name = rustls::pki_types::ServerName::try_from(host.to_string())
        .map_err(|_| format!("invalid server name {host}"))?;
    let conn = rustls::ClientConnection::new(Arc::new(config), server_name)
        .map_err(|e| format!("tls setup: {e}"))?;
    Ok(Box::new(rustls::StreamOwned::new(conn, tcp)))
}

// ------------------------------------------------------------ IMAP

/// Untagged lines, FETCH literals, and the tagged status.
type ImapResponse = (Vec<String>, Vec<Vec<u8>>, String);

struct ImapClient {
    reader: BufReader<Box<dyn ReadWrite>>,
    tag: u32,
}

fn imap_quote(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

impl ImapClient {
    fn new(stream: Box<dyn ReadWrite>) -> Result<Self, String> {
        let mut client = ImapClient {
            reader: BufReader::new(stream),
            tag: 0,
        };
        let greeting = client.read_line()?;
        if !greeting.starts_with("* OK") {
            return Err(format!("unexpected IMAP greeting: {greeting}"));
        }
        Ok(client)
    }

    fn read_line(&mut self) -> Result<String, String> {
        let mut line = String::new();
        let n = self
            .reader
            .read_line(&mut line)
            .map_err(|e| format!("imap read: {e}"))?;
        if n == 0 {
            return Err("imap connection closed".to_string());
        }
        Ok(line.trim_end_matches(['\r', '\n']).to_string())
    }

    fn send_line(&mut self, line: &str) -> Result<(), String> {
        let writer = self.reader.get_mut();
        writer
            .write_all(line.as_bytes())
            .and_then(|_| writer.write_all(b"\r\n"))
            .and_then(|_| writer.flush())
            .map_err(|e| format!("imap write: {e}"))
    }

    /// Run a command, collecting untagged lines until the
    /// tagged completion. FETCH literals are returned in
    /// `literals` in order of appearance.
    fn command(&mut self, command: &str) -> Result<ImapResponse, String> {
        self.tag += 1;
        let tag = format!("a{}", self.tag);
        self.send_line(&format!("{tag} {command}"))?;
        let mut lines = Vec::new();
        let mut literals = Vec::new();
        loop {
            // A line may end with {n}: a literal follows.
            let mut raw = Vec::new();
            loop {
                let mut chunk = String::new();
                let n = self
                    .reader
                    .read_line(&mut chunk)
                    .map_err(|e| format!("imap read: {e}"))?;
                if n == 0 {
                    return Err("imap connection closed mid-response".to_string());
                }
                raw.extend_from_slice(chunk.as_bytes());
                let text = String::from_utf8_lossy(&raw).to_string();
                let trimmed = text.trim_end_matches(['\r', '\n']).to_string();
                if let Some(open) = trimmed.rfind('{') {
                    if trimmed.ends_with('}') {
                        if let Ok(size) = trimmed[open + 1..trimmed.len() - 1].parse::<usize>() {
                            let mut literal = vec![0u8; size];
                            self.reader
                                .read_exact(&mut literal)
                                .map_err(|e| format!("imap literal read: {e}"))?;
                            literals.push(literal);
                            // The remainder of the FETCH line
                            // (closing paren) arrives as its own
                            // line; keep reading this response.
                            continue;
                        }
                    }
                }
                break;
            }
            let line = String::from_utf8_lossy(&raw)
                .trim_end_matches(['\r', '\n'])
                .to_string();
            if line.starts_with(&format!("{tag} ")) {
                let status = line[tag.len() + 1..].to_string();
                return Ok((lines, literals, status));
            }
            lines.push(line);
        }
    }

    fn login(&mut self, user: &str, pass: &str) -> Result<(), String> {
        let (_, _, status) =
            self.command(&format!("LOGIN {} {}", imap_quote(user), imap_quote(pass)))?;
        if status.starts_with("OK") {
            Ok(())
        } else {
            Err(format!("imap login refused: {status}"))
        }
    }

    /// SELECT a folder; returns (uidvalidity, exists).
    fn select(&mut self, folder: &str) -> Result<(u64, u64), String> {
        let (lines, _, status) = self.command(&format!("SELECT {}", imap_quote(folder)))?;
        if !status.starts_with("OK") {
            return Err(format!("imap select {folder}: {status}"));
        }
        let mut validity = 0u64;
        let mut exists = 0u64;
        for line in &lines {
            if let Some(rest) = line.strip_prefix("* ") {
                if let Some(num) = rest.strip_suffix(" EXISTS") {
                    exists = num.trim().parse().unwrap_or(0);
                }
                if let Some(pos) = line.find("[UIDVALIDITY ") {
                    let tail = &line[pos + 13..];
                    if let Some(end) = tail.find(']') {
                        validity = tail[..end].trim().parse().unwrap_or(0);
                    }
                }
            }
        }
        Ok((validity, exists))
    }

    fn search_all_uids(&mut self) -> Result<Vec<u64>, String> {
        let (lines, _, status) = self.command("UID SEARCH ALL")?;
        if !status.starts_with("OK") {
            return Err(format!("imap search: {status}"));
        }
        let mut uids = Vec::new();
        for line in &lines {
            if let Some(rest) = line.strip_prefix("* SEARCH") {
                for part in rest.split_whitespace() {
                    if let Ok(uid) = part.parse::<u64>() {
                        uids.push(uid);
                    }
                }
            }
        }
        uids.sort_unstable();
        Ok(uids)
    }

    fn fetch_message(&mut self, uid: u64) -> Result<Vec<u8>, String> {
        let (_, literals, status) = self.command(&format!("UID FETCH {uid} (RFC822)"))?;
        if !status.starts_with("OK") {
            return Err(format!("imap fetch {uid}: {status}"));
        }
        literals
            .into_iter()
            .next()
            .ok_or_else(|| format!("imap fetch {uid}: no message literal"))
    }

    fn logout(&mut self) {
        let _ = self.command("LOGOUT");
    }
}

fn open_imap(
    config: &MailServerConfig,
    folder: &str,
) -> Result<(ImapClient, u64, Vec<u64>), String> {
    let stream = connect(&config.imap_host, config.imap_port, config.tls)?;
    let mut client = ImapClient::new(stream)?;
    client.login(&config.user, &config.pass)?;
    let (validity, _) = client.select(folder)?;
    let uids = client.search_all_uids()?;
    Ok((client, validity, uids))
}

fn parse_checkpoint(checkpoint: &str) -> (u64, u64) {
    let mut parts = checkpoint.split(':');
    let validity = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    let uid = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    (validity, uid)
}

// ------------------------------------------------------------ RFC 822

fn unfold_headers(raw: &[u8]) -> (Vec<(String, String)>, usize) {
    let text = String::from_utf8_lossy(raw);
    let mut headers = Vec::new();
    let mut body_start = text.len();
    let mut current: Option<(String, String)> = None;
    let mut offset = 0usize;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_end_matches(['\r', '\n']);
        offset += line.len();
        if trimmed.is_empty() {
            body_start = offset;
            break;
        }
        if trimmed.starts_with(' ') || trimmed.starts_with('\t') {
            if let Some(cur) = current.as_mut() {
                cur.1.push(' ');
                cur.1.push_str(trimmed.trim());
                continue;
            }
        }
        if let Some(mut done) = current.take() {
            done.1 = done.1.trim().to_string();
            headers.push(done);
        }
        if let Some(colon) = trimmed.find(':') {
            current = Some((
                trimmed[..colon].trim().to_lowercase(),
                trimmed[colon + 1..].trim().to_string(),
            ));
        }
    }
    if let Some(mut done) = current.take() {
        done.1 = done.1.trim().to_string();
        headers.push(done);
    }
    (headers, body_start)
}

fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
}

/// Decode an RFC 2047 encoded-word header value (UTF-8,
/// B or Q encoding); anything else passes through.
fn decode_header_value(value: &str) -> String {
    let mut out = String::new();
    let mut rest = value;
    while let Some(start) = rest.find("=?") {
        out.push_str(&rest[..start]);
        let tail = &rest[start + 2..];
        let end = match tail.find("?=") {
            Some(e) => e,
            None => {
                out.push_str(&rest[start..]);
                return out;
            }
        };
        let word = &tail[..end];
        let parts: Vec<&str> = word.splitn(3, '?').collect();
        if parts.len() == 3 {
            let decoded = match parts[1] {
                "B" | "b" => base64_decode(parts[2].as_bytes())
                    .map(|b| String::from_utf8_lossy(&b).to_string()),
                "Q" | "q" => Some(q_decode(parts[2], true)),
                _ => None,
            };
            match decoded {
                Some(d) => out.push_str(&d),
                None => out.push_str(&rest[start..start + 2 + end + 2]),
            }
        } else {
            out.push_str(&rest[start..start + 2 + end + 2]);
        }
        rest = &tail[end + 2..];
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn base64_decode(input: &[u8]) -> Option<Vec<u8>> {
    let mut table = [255u8; 256];
    for (i, c) in b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
        .iter()
        .enumerate()
    {
        table[*c as usize] = i as u8;
    }
    let mut out = Vec::new();
    let mut acc = 0u32;
    let mut bits = 0u32;
    for &c in input {
        if c == b'=' {
            break;
        }
        let v = table[c as usize];
        if v == 255 {
            continue;
        }
        acc = (acc << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

fn q_decode(input: &str, header_style: bool) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'=' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(b) => {
                        out.push(b);
                        i += 3;
                    }
                    Err(_) => {
                        out.push(bytes[i]);
                        i += 1;
                    }
                }
            }
            b'_' if header_style => {
                out.push(b' ');
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

fn decode_transfer(body: &str, encoding: &str) -> String {
    match encoding.to_lowercase().as_str() {
        "base64" => base64_decode(body.as_bytes())
            .map(|b| String::from_utf8_lossy(&b).to_string())
            .unwrap_or_default(),
        "quoted-printable" => q_decode(body, false),
        _ => body.to_string(),
    }
}

/// The readable text of a message: the first text/plain
/// part for multipart, else the decoded body.
fn message_text(headers: &[(String, String)], body: &str) -> String {
    let content_type = header(headers, "content-type")
        .unwrap_or("text/plain")
        .to_string();
    let encoding = header(headers, "content-transfer-encoding")
        .unwrap_or("7bit")
        .to_string();
    if content_type.to_lowercase().starts_with("multipart/") {
        let boundary = content_type
            .split(';')
            .find_map(|p| {
                let p = p.trim();
                p.strip_prefix("boundary=")
                    .map(|b| b.trim_matches('"').to_string())
            })
            .unwrap_or_default();
        if !boundary.is_empty() {
            let marker = format!("--{boundary}");
            for part in body.split(&marker) {
                let part = part.trim_start_matches(['\r', '\n']);
                if part.is_empty() || part.starts_with("--") {
                    continue;
                }
                let (part_headers, start) = unfold_headers(part.as_bytes());
                let part_type = header(&part_headers, "content-type")
                    .unwrap_or("text/plain")
                    .to_lowercase();
                if part_type.starts_with("text/plain") {
                    let part_encoding = header(&part_headers, "content-transfer-encoding")
                        .unwrap_or("7bit")
                        .to_string();
                    let text = String::from_utf8_lossy(&part.as_bytes()[start.min(part.len())..])
                        .to_string();
                    return decode_transfer(&text, &part_encoding);
                }
            }
        }
        return String::new();
    }
    decode_transfer(body, &encoding)
}

fn addr_list(value: Option<&str>) -> Vec<String> {
    let mut out = Vec::new();
    for part in value.unwrap_or("").split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        if let (Some(a), Some(b)) = (part.find('<'), part.find('>')) {
            out.push(part[a + 1..b].to_string());
        } else {
            out.push(part.to_string());
        }
    }
    out
}

/// RFC 2822 date to epoch millis; 0 when unparseable.
fn parse_date_millis(value: &str) -> i64 {
    let cleaned = value.split('(').next().unwrap_or("").trim().to_string();
    let tokens: Vec<&str> = cleaned.split_whitespace().collect();
    // [Day,] DD Mon YYYY HH:MM:SS zone
    let mut idx = 0;
    if tokens.get(idx).map(|t| t.ends_with(',')).unwrap_or(false) {
        idx += 1;
    }
    let day: i64 = tokens.get(idx).and_then(|t| t.parse().ok()).unwrap_or(0);
    let month = match tokens.get(idx + 1).map(|t| t.to_lowercase()) {
        Some(m) => [
            "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
        ]
        .iter()
        .position(|&x| m.starts_with(x))
        .map(|p| p as i64 + 1)
        .unwrap_or(1),
        None => 1,
    };
    let year: i64 = tokens
        .get(idx + 2)
        .and_then(|t| t.parse().ok())
        .unwrap_or(1970);
    let time = tokens.get(idx + 3).copied().unwrap_or("00:00:00");
    let mut tparts = time.split(':');
    let hour: i64 = tparts.next().and_then(|t| t.parse().ok()).unwrap_or(0);
    let minute: i64 = tparts.next().and_then(|t| t.parse().ok()).unwrap_or(0);
    let second: i64 = tparts.next().and_then(|t| t.parse().ok()).unwrap_or(0);
    let zone = tokens.get(idx + 4).copied().unwrap_or("+0000");
    let zone_offset_secs: i64 = if zone.len() == 5 {
        let sign = if zone.starts_with('-') { -1 } else { 1 };
        let zh: i64 = zone[1..3].parse().unwrap_or(0);
        let zm: i64 = zone[3..5].parse().unwrap_or(0);
        sign * (zh * 3600 + zm * 60)
    } else {
        0
    };
    // Days from civil (Howard Hinnant's algorithm).
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    let secs = days * 86400 + hour * 3600 + minute * 60 + second - zone_offset_secs;
    secs * 1000
}

fn change_from_message(
    config: &MailServerConfig,
    folder: &str,
    validity: u64,
    uid: u64,
    raw: &[u8],
) -> ProviderChange {
    let (headers, body_start) = unfold_headers(raw);
    let body_raw = String::from_utf8_lossy(&raw[body_start.min(raw.len())..]).to_string();
    let message_id = header(&headers, "message-id")
        .unwrap_or("")
        .trim()
        .trim_matches(['<', '>'])
        .to_string();
    let references = header(&headers, "references").unwrap_or("");
    let in_reply_to = header(&headers, "in-reply-to").unwrap_or("");
    let thread_id = references
        .split_whitespace()
        .next()
        .map(|s| s.trim_matches(['<', '>']).to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            let v = in_reply_to.trim().trim_matches(['<', '>']).to_string();
            if v.is_empty() {
                None
            } else {
                Some(v)
            }
        })
        .unwrap_or_else(|| message_id.clone());
    let from = decode_header_value(header(&headers, "from").unwrap_or(""));
    let from_addr = addr_list(Some(&from))
        .into_iter()
        .next()
        .unwrap_or(from.clone());
    let direction = if from_addr.eq_ignore_ascii_case(&config.user) {
        "outbound"
    } else {
        "inbound"
    };
    let payload = serde_json::json!({
        "thread_id": thread_id,
        "message_id": message_id,
        "subject": decode_header_value(header(&headers, "subject").unwrap_or("")),
        "folder": folder,
        "sent_at": parse_date_millis(header(&headers, "date").unwrap_or("")),
        "direction": direction,
        "from": from_addr,
        "to": addr_list(header(&headers, "to")),
        "cc": addr_list(header(&headers, "cc")),
        "bcc": [],
        "body": message_text(&headers, &body_raw),
        "attachments": [],
    });
    ProviderChange {
        external_object_id: folder.to_string(),
        external_id: if message_id.is_empty() {
            format!("uid:{uid}")
        } else {
            message_id
        },
        version: uid,
        checkpoint: format!("{validity}:{uid}"),
        payload,
    }
}

// ------------------------------------------------------------ SMTP

struct SmtpClient {
    reader: BufReader<Box<dyn ReadWrite>>,
}

impl SmtpClient {
    fn new(stream: Box<dyn ReadWrite>) -> Result<Self, String> {
        let mut client = SmtpClient {
            reader: BufReader::new(stream),
        };
        let greeting = client.read_reply()?;
        if !greeting.starts_with("220") {
            return Err(format!("unexpected SMTP greeting: {greeting}"));
        }
        Ok(client)
    }

    fn read_reply(&mut self) -> Result<String, String> {
        loop {
            let mut line = String::new();
            let n = self
                .reader
                .read_line(&mut line)
                .map_err(|e| format!("smtp read: {e}"))?;
            if n == 0 {
                return Err("smtp connection closed".to_string());
            }
            let line = line.trim_end().to_string();
            // "250-..." continues; "250 ..." ends the reply.
            if line.len() < 4 || line.as_bytes()[3] == b' ' {
                return Ok(line);
            }
        }
    }

    fn send_line(&mut self, line: &str) -> Result<(), String> {
        let writer = self.reader.get_mut();
        writer
            .write_all(line.as_bytes())
            .and_then(|_| writer.write_all(b"\r\n"))
            .and_then(|_| writer.flush())
            .map_err(|e| format!("smtp write: {e}"))
    }

    fn command(&mut self, line: &str, expect: &str) -> Result<String, String> {
        self.send_line(line)?;
        let reply = self.read_reply()?;
        if reply.starts_with(expect) {
            Ok(reply)
        } else {
            Err(reply)
        }
    }
}

pub(crate) fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in input.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(TABLE[(n >> 18) as usize & 63] as char);
        out.push(TABLE[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            TABLE[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

fn smtp_send(
    config: &MailServerConfig,
    payload: &serde_json::Value,
    idempotency_key: &str,
) -> SubmitOutcome {
    let to_list: Vec<String> = payload["to"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();
    let cc_list: Vec<String> = payload["cc"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();
    let bcc_list: Vec<String> = payload["bcc"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();
    let subject = payload["subject"].as_str().unwrap_or("");
    let body = payload["body"].as_str().unwrap_or("");
    if to_list.is_empty() {
        return SubmitOutcome::Rejected("no recipients".to_string());
    }
    let stream = match connect(&config.smtp_host, config.smtp_port, config.tls) {
        Ok(s) => s,
        Err(e) => return SubmitOutcome::Unknown(format!("connect: {e}")),
    };
    let mut client = match SmtpClient::new(stream) {
        Ok(c) => c,
        Err(e) => return SubmitOutcome::Unknown(e),
    };
    let domain = config
        .user
        .split('@')
        .nth(1)
        .unwrap_or("localhost")
        .to_string();
    if let Err(e) = client.command(&format!("EHLO {domain}"), "250") {
        return SubmitOutcome::Rejected(format!("ehlo: {e}"));
    }
    if let Err(e) = client.command("AUTH LOGIN", "334") {
        return SubmitOutcome::Rejected(format!("auth start: {e}"));
    }
    if let Err(e) = client.command(&base64_encode(config.user.as_bytes()), "334") {
        return SubmitOutcome::Rejected(format!("auth user: {e}"));
    }
    if let Err(e) = client.command(&base64_encode(config.pass.as_bytes()), "235") {
        return SubmitOutcome::Rejected(format!("auth refused: {e}"));
    }
    if let Err(e) = client.command(&format!("MAIL FROM:<{}>", config.user), "250") {
        return SubmitOutcome::Rejected(format!("mail from: {e}"));
    }
    for rcpt in to_list.iter().chain(cc_list.iter()).chain(bcc_list.iter()) {
        if let Err(e) = client.command(&format!("RCPT TO:<{rcpt}>"), "250") {
            return SubmitOutcome::Rejected(format!("rcpt {rcpt}: {e}"));
        }
    }
    if let Err(e) = client.command("DATA", "354") {
        return SubmitOutcome::Rejected(format!("data: {e}"));
    }
    let message_id = format!("{}@{}", idempotency_key.replace(':', "-"), domain);
    let mut message = String::new();
    message.push_str(&format!("From: {}\r\n", config.user));
    message.push_str(&format!("To: {}\r\n", to_list.join(", ")));
    if !cc_list.is_empty() {
        message.push_str(&format!("Cc: {}\r\n", cc_list.join(", ")));
    }
    message.push_str(&format!("Subject: {subject}\r\n"));
    message.push_str(&format!("Message-ID: <{message_id}>\r\n"));
    message.push_str("Content-Type: text/plain; charset=utf-8\r\n");
    message.push_str("\r\n");
    for line in body.lines() {
        if line.starts_with('.') {
            message.push('.');
        }
        message.push_str(line);
        message.push_str("\r\n");
    }
    message.push_str(".\r\n");
    let writer = client.reader.get_mut();
    if writer
        .write_all(message.as_bytes())
        .and_then(|_| writer.flush())
        .is_err()
    {
        return SubmitOutcome::Unknown("write failed during DATA".to_string());
    }
    match client.read_reply() {
        Ok(reply) if reply.starts_with("250") => SubmitOutcome::Accepted(message_id),
        Ok(reply) => SubmitOutcome::Unknown(format!("ambiguous DATA result: {reply}")),
        Err(e) => SubmitOutcome::Unknown(e),
    }
}

// ------------------------------------------------------------ the port

pub struct ImapProvider;

impl ProviderPort for ImapProvider {
    fn fetch_backfill_page(
        &self,
        connection: &ProviderConnection,
        stream: &SyncStream,
        cursor: Option<&str>,
    ) -> Result<BackfillPage, String> {
        let config = config_for(connection)?;
        let folder = stream.external_object_id.clone();
        let after: u64 = cursor.and_then(|c| c.parse().ok()).unwrap_or(0);
        let (mut client, validity, uids) = open_imap(&config, &folder)?;
        let pending: Vec<u64> = uids.into_iter().filter(|u| *u > after).collect();
        let mut changes = Vec::new();
        let mut last = after;
        for uid in pending.iter().take(PAGE_SIZE) {
            match client.fetch_message(*uid) {
                Ok(raw) => {
                    changes.push(change_from_message(&config, &folder, validity, *uid, &raw));
                    last = *uid;
                }
                Err(e) => {
                    client.logout();
                    return Err(e);
                }
            }
        }
        let done = pending.len() <= PAGE_SIZE;
        client.logout();
        Ok(BackfillPage {
            changes,
            next_cursor: if done { None } else { Some(last.to_string()) },
            done,
        })
    }

    fn fetch_changes(
        &self,
        connection: &ProviderConnection,
        stream: &SyncStream,
        checkpoint: &str,
    ) -> Result<Vec<ProviderChange>, String> {
        let config = config_for(connection)?;
        let folder = stream.external_object_id.clone();
        let (seen_validity, seen_uid) = parse_checkpoint(checkpoint);
        let (mut client, validity, uids) = open_imap(&config, &folder)?;
        let fresh: Vec<u64> = if validity != seen_validity {
            uids
        } else {
            uids.into_iter().filter(|u| *u > seen_uid).collect()
        };
        let mut changes = Vec::new();
        for uid in fresh {
            let raw = client.fetch_message(uid)?;
            changes.push(change_from_message(&config, &folder, validity, uid, &raw));
        }
        client.logout();
        Ok(changes)
    }

    fn head_checkpoint(
        &self,
        connection: &ProviderConnection,
        stream: &SyncStream,
    ) -> Result<String, String> {
        let config = config_for(connection)?;
        let (mut client, validity, uids) = open_imap(&config, &stream.external_object_id)?;
        let max = uids.iter().max().copied().unwrap_or(0);
        client.logout();
        Ok(format!("{validity}:{max}"))
    }

    fn submit(
        &self,
        connection: &ProviderConnection,
        kind: &str,
        idempotency_key: &str,
        payload: &serde_json::Value,
    ) -> SubmitOutcome {
        if kind != "mail.send" {
            return SubmitOutcome::Rejected(format!("unsupported submit kind {kind}"));
        }
        let config = match config_for(connection) {
            Ok(c) => c,
            Err(e) => return SubmitOutcome::Rejected(e),
        };
        smtp_send(&config, payload, idempotency_key)
    }

    fn revoke(&self, _connection: &ProviderConnection) -> Result<(), String> {
        // An app-password connection has nothing to revoke
        // server-side; disconnect is a local act.
        Ok(())
    }
}

/// Routes each connection to its adapter: "imap" to the
/// IMAP/SMTP adapter, everything else to the simulated
/// provider (demo connections and the acceptance tests).
pub struct DispatchProvider {
    simulated: SimulatedProvider,
    imap: ImapProvider,
    caldav: crate::caldav_provider::CalDavProvider,
}

impl DispatchProvider {
    pub fn new() -> Self {
        DispatchProvider {
            simulated: SimulatedProvider::new(),
            imap: ImapProvider,
            caldav: crate::caldav_provider::CalDavProvider,
        }
    }
}

impl Default for DispatchProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl ProviderPort for DispatchProvider {
    fn fetch_backfill_page(
        &self,
        connection: &ProviderConnection,
        stream: &SyncStream,
        cursor: Option<&str>,
    ) -> Result<BackfillPage, String> {
        if connection.provider == "imap" {
            self.imap.fetch_backfill_page(connection, stream, cursor)
        } else if connection.provider == "caldav" {
            self.caldav.fetch_backfill_page(connection, stream, cursor)
        } else {
            self.simulated
                .fetch_backfill_page(connection, stream, cursor)
        }
    }

    fn fetch_changes(
        &self,
        connection: &ProviderConnection,
        stream: &SyncStream,
        checkpoint: &str,
    ) -> Result<Vec<ProviderChange>, String> {
        if connection.provider == "imap" {
            self.imap.fetch_changes(connection, stream, checkpoint)
        } else if connection.provider == "caldav" {
            self.caldav.fetch_changes(connection, stream, checkpoint)
        } else {
            self.simulated.fetch_changes(connection, stream, checkpoint)
        }
    }

    fn head_checkpoint(
        &self,
        connection: &ProviderConnection,
        stream: &SyncStream,
    ) -> Result<String, String> {
        if connection.provider == "imap" {
            self.imap.head_checkpoint(connection, stream)
        } else if connection.provider == "caldav" {
            self.caldav.head_checkpoint(connection, stream)
        } else {
            self.simulated.head_checkpoint(connection, stream)
        }
    }

    fn submit(
        &self,
        connection: &ProviderConnection,
        kind: &str,
        idempotency_key: &str,
        payload: &serde_json::Value,
    ) -> SubmitOutcome {
        if connection.provider == "imap" {
            self.imap.submit(connection, kind, idempotency_key, payload)
        } else if connection.provider == "caldav" {
            self.caldav
                .submit(connection, kind, idempotency_key, payload)
        } else {
            self.simulated
                .submit(connection, kind, idempotency_key, payload)
        }
    }

    fn revoke(&self, connection: &ProviderConnection) -> Result<(), String> {
        if connection.provider == "imap" {
            self.imap.revoke(connection)
        } else if connection.provider == "caldav" {
            self.caldav.revoke(connection)
        } else {
            self.simulated.revoke(connection)
        }
    }
}
