//! The PostgreSQL implementation of the store boundary.
//!
//! One table holds every record, keyed by (collection, key) —
//! the boundary's own shape, so the implementation is a direct
//! mapping with no schema opinions of its own. A second table
//! holds blob bytes. `transact` runs inside one database
//! transaction, which is what makes the boundary's atomicity
//! promise true here.
//!
//! The store holds a single connection, and it survives the
//! database going away: every operation runs through `run`,
//! which reconnects once when it finds the connection closed
//! (a database restart, a network drop) and retries the
//! operation on the fresh connection before reporting the
//! store unavailable. Retrying is safe here: a dead connection
//! means the interrupted work was rolled back by the server,
//! and the boundary's operations are idempotent record writes.

use intendant_core_store::{BlobStore, Store, StoreError, StoreResult, WriteOp};
use postgres::{Client, NoTls};
use std::sync::Mutex;

pub struct PgStore {
    client: Mutex<Client>,
    /// Kept so a dead connection can be replaced. Never logged.
    connection: String,
}

fn unavailable(e: postgres::Error) -> StoreError {
    StoreError::Unavailable(e.to_string())
}

const DDL: &str = "CREATE TABLE IF NOT EXISTS records (
         collection TEXT NOT NULL,
         key TEXT NOT NULL,
         value BYTEA NOT NULL,
         PRIMARY KEY (collection, key)
     );
     CREATE TABLE IF NOT EXISTS blobs (
         blob_id TEXT PRIMARY KEY,
         bytes BYTEA NOT NULL
     );";

impl PgStore {
    /// Connect and ensure the storage tables exist. The
    /// connection string comes from the deployment (DATABASE_URL);
    /// it is never logged.
    pub fn connect(connection: &str) -> StoreResult<PgStore> {
        let mut client = Client::connect(connection, NoTls).map_err(unavailable)?;
        client.batch_execute(DDL).map_err(unavailable)?;
        Ok(PgStore {
            client: Mutex::new(client),
            connection: connection.to_string(),
        })
    }

    /// Replace the held connection with a fresh one.
    fn reconnect(&self, client: &mut Client) -> StoreResult<()> {
        let mut fresh = Client::connect(&self.connection, NoTls).map_err(unavailable)?;
        fresh.batch_execute(DDL).map_err(unavailable)?;
        *client = fresh;
        Ok(())
    }

    /// Run `op` against the held connection. If the connection
    /// turns out to be closed — before the operation or because
    /// it failed — reconnect once and run the operation again on
    /// the fresh connection; only then surface the failure.
    fn run<T>(&self, op: impl Fn(&mut Client) -> Result<T, postgres::Error>) -> StoreResult<T> {
        let mut client = self
            .client
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if client.is_closed() {
            self.reconnect(&mut client)?;
        }
        match op(&mut client) {
            Ok(value) => Ok(value),
            Err(first) => {
                if !client.is_closed() {
                    return Err(unavailable(first));
                }
                self.reconnect(&mut client)?;
                op(&mut client).map_err(unavailable)
            }
        }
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
        self.run(|client| {
            let row = client.query_opt(
                "SELECT value FROM records WHERE collection = $1 AND key = $2",
                &[&collection, &key],
            )?;
            Ok(row.map(|r| r.get::<_, Vec<u8>>(0)))
        })
    }

    fn put(&self, collection: &str, key: &str, value: Vec<u8>) -> StoreResult<()> {
        self.run(|client| {
            client.execute(
                "INSERT INTO records (collection, key, value) VALUES ($1, $2, $3)
                 ON CONFLICT (collection, key) DO UPDATE SET value = EXCLUDED.value",
                &[&collection, &key, &value],
            )?;
            Ok(())
        })
    }

    fn remove(&self, collection: &str, key: &str) -> StoreResult<()> {
        self.run(|client| {
            client.execute(
                "DELETE FROM records WHERE collection = $1 AND key = $2",
                &[&collection, &key],
            )?;
            Ok(())
        })
    }

    fn scan_prefix(&self, collection: &str, prefix: &str) -> StoreResult<Vec<(String, Vec<u8>)>> {
        self.run(|client| {
            let pattern = like_prefix(prefix);
            let rows = client.query(
                "SELECT key, value FROM records
                 WHERE collection = $1 AND key LIKE $2
                 ORDER BY key ASC",
                &[&collection, &pattern],
            )?;
            Ok(rows
                .into_iter()
                .map(|r| (r.get::<_, String>(0), r.get::<_, Vec<u8>>(1)))
                .collect())
        })
    }

    fn transact(&self, ops: &[WriteOp]) -> StoreResult<()> {
        self.run(|client| {
            let mut tx = client.transaction()?;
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
                        )?;
                    }
                    WriteOp::Remove { collection, key } => {
                        tx.execute(
                            "DELETE FROM records WHERE collection = $1 AND key = $2",
                            &[collection, key],
                        )?;
                    }
                }
            }
            tx.commit()
        })
    }
}

impl BlobStore for PgStore {
    fn put_blob(&self, blob_id: &str, bytes: &[u8]) -> StoreResult<()> {
        self.run(|client| {
            client.execute(
                "INSERT INTO blobs (blob_id, bytes) VALUES ($1, $2)
                 ON CONFLICT (blob_id) DO UPDATE SET bytes = EXCLUDED.bytes",
                &[&blob_id, &bytes],
            )?;
            Ok(())
        })
    }

    fn get_blob(&self, blob_id: &str) -> StoreResult<Option<Vec<u8>>> {
        self.run(|client| {
            let row =
                client.query_opt("SELECT bytes FROM blobs WHERE blob_id = $1", &[&blob_id])?;
            Ok(row.map(|r| r.get::<_, Vec<u8>>(0)))
        })
    }

    fn remove_blob(&self, blob_id: &str) -> StoreResult<()> {
        self.run(|client| {
            client.execute("DELETE FROM blobs WHERE blob_id = $1", &[&blob_id])?;
            Ok(())
        })
    }
}
