//! Persistence boundary for the intendant core.
//!
//! The core defines what must be stored and retrieved; it does not know
//! which implementation answers. The server provides a PostgreSQL-backed
//! implementation; shells provide an embedded one; tests use the in-memory
//! reference implementation in this crate.
//!
//! Records are opaque bytes at this boundary. Domain code serialises its
//! own records; the store is keyed by (collection, key) so a record's
//! identity is stable and externally referenceable.

use std::collections::BTreeMap;
use std::sync::RwLock;

/// Errors a store implementation may return. Storage failures are not
/// domain failures: domain code maps them to its service-error class.
#[derive(Debug)]
pub enum StoreError {
    /// The backing store could not complete the operation.
    Unavailable(String),
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StoreError::Unavailable(msg) => write!(f, "store unavailable: {msg}"),
        }
    }
}

impl std::error::Error for StoreError {}

pub type StoreResult<T> = Result<T, StoreError>;

/// One write inside an atomic batch.
#[derive(Debug, Clone)]
pub enum WriteOp {
    Put {
        collection: String,
        key: String,
        value: Vec<u8>,
    },
    Remove {
        collection: String,
        key: String,
    },
}

/// The record store contract. Implementations must apply `transact`
/// atomically: either every write in the batch lands or none does.
pub trait Store: Send + Sync {
    /// Fetch one record by collection and key.
    fn get(&self, collection: &str, key: &str) -> StoreResult<Option<Vec<u8>>>;
    /// Insert or replace one record.
    fn put(&self, collection: &str, key: &str, value: Vec<u8>) -> StoreResult<()>;
    /// Remove one record if present.
    fn remove(&self, collection: &str, key: &str) -> StoreResult<()>;
    /// List (key, value) pairs in a collection whose key starts with
    /// `prefix`, in ascending key order.
    fn scan_prefix(&self, collection: &str, prefix: &str) -> StoreResult<Vec<(String, Vec<u8>)>>;
    /// List every (key, value) pair in a collection, in ascending key order.
    fn scan_all(&self, collection: &str) -> StoreResult<Vec<(String, Vec<u8>)>> {
        self.scan_prefix(collection, "")
    }
    /// Apply a batch of writes atomically.
    fn transact(&self, ops: &[WriteOp]) -> StoreResult<()>;
}

/// Binary content storage (file bytes). Kept separate from the record
/// store: bytes live behind the deployment's object storage, records
/// behind the record store.
pub trait BlobStore: Send + Sync {
    fn put_blob(&self, blob_id: &str, bytes: &[u8]) -> StoreResult<()>;
    fn get_blob(&self, blob_id: &str) -> StoreResult<Option<Vec<u8>>>;
    fn remove_blob(&self, blob_id: &str) -> StoreResult<()>;
}

type CollMap = BTreeMap<(String, String), Vec<u8>>;

/// In-memory reference implementation of both boundaries. Used by the
/// test suite and by embedded contexts that do not need durability.
#[derive(Default)]
pub struct MemStore {
    records: RwLock<CollMap>,
    blobs: RwLock<BTreeMap<String, Vec<u8>>>,
}

impl MemStore {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Store for MemStore {
    fn get(&self, collection: &str, key: &str) -> StoreResult<Option<Vec<u8>>> {
        let map = self.records.read().unwrap();
        Ok(map.get(&(collection.to_string(), key.to_string())).cloned())
    }

    fn put(&self, collection: &str, key: &str, value: Vec<u8>) -> StoreResult<()> {
        let mut map = self.records.write().unwrap();
        map.insert((collection.to_string(), key.to_string()), value);
        Ok(())
    }

    fn remove(&self, collection: &str, key: &str) -> StoreResult<()> {
        let mut map = self.records.write().unwrap();
        map.remove(&(collection.to_string(), key.to_string()));
        Ok(())
    }

    fn scan_prefix(&self, collection: &str, prefix: &str) -> StoreResult<Vec<(String, Vec<u8>)>> {
        let map = self.records.read().unwrap();
        let start = (collection.to_string(), prefix.to_string());
        let mut out = Vec::new();
        for ((coll, key), value) in map.range(start..) {
            if coll != collection {
                break;
            }
            if key.starts_with(prefix) {
                out.push((key.clone(), value.clone()));
            }
        }
        Ok(out)
    }

    fn transact(&self, ops: &[WriteOp]) -> StoreResult<()> {
        let mut map = self.records.write().unwrap();
        for op in ops {
            match op {
                WriteOp::Put {
                    collection,
                    key,
                    value,
                } => {
                    map.insert((collection.clone(), key.clone()), value.clone());
                }
                WriteOp::Remove { collection, key } => {
                    map.remove(&(collection.clone(), key.clone()));
                }
            }
        }
        Ok(())
    }
}

impl BlobStore for MemStore {
    fn put_blob(&self, blob_id: &str, bytes: &[u8]) -> StoreResult<()> {
        let mut map = self.blobs.write().unwrap();
        map.insert(blob_id.to_string(), bytes.to_vec());
        Ok(())
    }

    fn get_blob(&self, blob_id: &str) -> StoreResult<Option<Vec<u8>>> {
        let map = self.blobs.read().unwrap();
        Ok(map.get(blob_id).cloned())
    }

    fn remove_blob(&self, blob_id: &str) -> StoreResult<()> {
        let mut map = self.blobs.write().unwrap();
        map.remove(blob_id);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transact_applies_and_scan_is_ordered() {
        let store = MemStore::new();
        store
            .transact(&[
                WriteOp::Put {
                    collection: "c".into(),
                    key: "b".into(),
                    value: vec![2],
                },
                WriteOp::Put {
                    collection: "c".into(),
                    key: "a".into(),
                    value: vec![1],
                },
            ])
            .unwrap();
        let rows = store.scan_prefix("c", "").unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].0, "a");
        store
            .transact(&[WriteOp::Remove {
                collection: "c".into(),
                key: "a".into(),
            }])
            .unwrap();
        assert!(store.get("c", "a").unwrap().is_none());
    }

    #[test]
    fn blob_round_trip() {
        let store = MemStore::new();
        store.put_blob("b1", b"hello").unwrap();
        assert_eq!(store.get_blob("b1").unwrap().unwrap(), b"hello");
        store.remove_blob("b1").unwrap();
        assert!(store.get_blob("b1").unwrap().is_none());
    }
}
