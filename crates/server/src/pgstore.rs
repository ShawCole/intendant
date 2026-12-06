//! The PostgreSQL implementation of the store boundary.
//!
//! One table holds every record, keyed by (collection, key) —
//! the boundary's own shape, so the implementation is a direct
//! mapping with no schema opinions of its own. A second table
//! holds blob bytes. `transact` runs inside one database
//! transaction, which is what makes the boundary's atomicity
//! promise true here.

use intendant_core_store::{BlobStore, Store, StoreError, StoreResult, WriteOp};
use postgres::{Client, NoTls};
use std::sync::Mutex;

pub struct PgStore {
    client: Mutex<Client>,
}

fn unavailable(e: postgres::Error) -> StoreError {
    StoreError::Unavailable(e.to_string())
}

impl PgStore {
    /// Connect and ensure the storage tables exist. The
    /// connection string comes from the deployment (DATABASE_URL);
    /// it is never logged.
    pub fn connect(connection: &str) -> StoreResult<PgStore> {
        let mut client = Client::connect(connection, NoTls).map_err(unavailable)?;
        client
            .batch_execute(
                "CREATE TABLE IF NOT EXISTS records (
                     collection TEXT NOT NULL,
                     key TEXT NOT NULL,
                     value BYTEA NOT NULL,
                     PRIMARY KEY (collection, key)
                 );
                 CREATE TABLE IF NOT EXISTS blobs (
                     blob_id TEXT PRIMARY KEY,
                     bytes BYTEA NOT NULL
                 );",
            )
            .map_err(unavailable)?;
        Ok(PgStore {
            client: Mutex::new(client),
        })
    }
}

/// Escape a key prefix for a LIKE pattern: the pattern characters
/// lose their special meaning, so the prefix matches literally.
fn like_prefix(prefix: &str) -> String {
    let mut out = String::with_capacity(prefix.len() + 1);
    for ch in prefix.chars() {
        if matches!(ch, '%' | '_' | '\\') {
            out.push('\\');
        }
        out.push(ch);
    }
    out.push('%');
    out
}

impl Store for PgStore {
    fn get(&self, collection: &str, key: &str) -> StoreResult<Option<Vec<u8>>> {
        let mut client = self.client.lock().unwrap();
        let row = client
            .query_opt(
                "SELECT value FROM records WHERE collection = $1 AND key = $2",
                &[&collection, &key],
            )
            .map_err(unavailable)?;
        Ok(row.map(|r| r.get::<_, Vec<u8>>(0)))
    }

    fn put(&self, collection: &str, key: &str, value: Vec<u8>) -> StoreResult<()> {
        let mut client = self.client.lock().unwrap();
        client
            .execute(
                "INSERT INTO records (collection, key, value) VALUES ($1, $2, $3)
                 ON CONFLICT (collection, key) DO UPDATE SET value = EXCLUDED.value",
                &[&collection, &key, &value],
            )
            .map_err(unavailable)?;
        Ok(())
    }

    fn remove(&self, collection: &str, key: &str) -> StoreResult<()> {
        let mut client = self.client.lock().unwrap();
        client
            .execute(
                "DELETE FROM records WHERE collection = $1 AND key = $2",
                &[&collection, &key],
            )
            .map_err(unavailable)?;
        Ok(())
    }

    fn scan_prefix(&self, collection: &str, prefix: &str) -> StoreResult<Vec<(String, Vec<u8>)>> {
        let mut client = self.client.lock().unwrap();
        let pattern = like_prefix(prefix);
        let rows = client
            .query(
                "SELECT key, value FROM records
                 WHERE collection = $1 AND key LIKE $2
                 ORDER BY key ASC",
                &[&collection, &pattern],
            )
            .map_err(unavailable)?;
        Ok(rows
            .into_iter()
            .map(|r| (r.get::<_, String>(0), r.get::<_, Vec<u8>>(1)))
            .collect())
    }

    fn transact(&self, ops: &[WriteOp]) -> StoreResult<()> {
        let mut client = self.client.lock().unwrap();
        let mut tx = client.transaction().map_err(unavailable)?;
        for op in ops {
            match op {
                WriteOp::Put {
                    collection,
                    key,
                    value,
                } => {
                    tx.execute(
                        "INSERT INTO records (collection, key, value) VALUES ($1, $2, $3)
                         ON CONFLICT (collection, key) DO UPDATE SET value = EXCLUDED.value",
                        &[collection, key, value],
                    )
                    .map_err(unavailable)?;
                }
                WriteOp::Remove { collection, key } => {
                    tx.execute(
                        "DELETE FROM records WHERE collection = $1 AND key = $2",
                        &[collection, key],
                    )
                    .map_err(unavailable)?;
                }
            }
        }
        tx.commit().map_err(unavailable)?;
        Ok(())
    }
}

impl BlobStore for PgStore {
    fn put_blob(&self, blob_id: &str, bytes: &[u8]) -> StoreResult<()> {
        let mut client = self.client.lock().unwrap();
        client
            .execute(
                "INSERT INTO blobs (blob_id, bytes) VALUES ($1, $2)
                 ON CONFLICT (blob_id) DO UPDATE SET bytes = EXCLUDED.bytes",
                &[&blob_id, &bytes],
            )
            .map_err(unavailable)?;
        Ok(())
    }

    fn get_blob(&self, blob_id: &str) -> StoreResult<Option<Vec<u8>>> {
        let mut client = self.client.lock().unwrap();
        let row = client
            .query_opt("SELECT bytes FROM blobs WHERE blob_id = $1", &[&blob_id])
            .map_err(unavailable)?;
        Ok(row.map(|r| r.get::<_, Vec<u8>>(0)))
    }

    fn remove_blob(&self, blob_id: &str) -> StoreResult<()> {
        let mut client = self.client.lock().unwrap();
        client
            .execute("DELETE FROM blobs WHERE blob_id = $1", &[&blob_id])
            .map_err(unavailable)?;
        Ok(())
    }
}
