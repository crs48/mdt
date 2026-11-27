//! Private JSON records are authoritative; SQLite is a disposable projection.
//! Collection names/columns are an application allowlist, never executable file content.
use crate::library;
use anyhow::{Context, Result, ensure};
use fs2::FileExt;
use rusqlite::{Connection, Transaction, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    cell::Cell,
    collections::BTreeMap,
    fs::File,
    path::{Path, PathBuf},
};

const MAX_RECORD: usize = 32 * 1024 * 1024;
const MAX_SEQUENCE: u64 = 4_000_000;
#[derive(Clone, Copy, Serialize)]
pub struct Collection {
    pub name: &'static str,
    pub columns: &'static [&'static str],
    pub keys: usize,
    /// JSON TEXT columns are stored as structured JSON, not escaped database strings.
    pub json: &'static [&'static str],
}
#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Cursor {
    sequence: u64,
    checksum: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Change {
    collection: String,
    delete: bool,
    record: BTreeMap<String, Value>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    format: String,
    namespace: String,
    sequence: u64,
    previous: String,
    changes: Vec<Change>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Sealed {
    record: Record,
    checksum: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Ready {
    format: String,
    namespace: String,
    schema: String,
    collections: Value,
}

pub struct FileIndex {
    db: Connection,
    directory: PathBuf,
    namespace: &'static str,
    collections: &'static [Collection],
    poisoned: Cell<bool>,
}

impl FileIndex {
    pub fn open(
        root: &Path,
        namespace: &'static str,
        filename: &str,
        schema: &str,
        collections: &'static [Collection],
    ) -> Result<Self> {
        let identifier =
            |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_lowercase() || c == b'_');
        ensure!(
            identifier(namespace) && !collections.is_empty(),
            "Invalid file-state namespace"
        );
        for c in collections {
            ensure!(
                identifier(c.name)
                    && c.keys > 0
                    && c.keys <= c.columns.len()
                    && c.columns.iter().all(|v| identifier(v))
                    && c.json.iter().all(|v| c.columns.contains(v)),
                "Invalid collection schema"
            );
        }
        ensure!(
            !filename.contains(['/', '\\']) && filename.ends_with(".sqlite"),
            "Invalid index filename"
        );
        crate::identity::private_directory(root)?;
        let directory =
            library::create_directories(root, &Path::new(".mdt/private/state").join(namespace))?;
        let _guard = Self::lock(&directory)?;
        let path = library::checked_path(root, Path::new(filename))?;
        let open = || -> Result<Connection> {
            let db = Connection::open(&path)?;
            db.busy_timeout(std::time::Duration::from_secs(5))?;
            db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;")?;
            db.execute_batch(schema)?;
            db.execute_batch("CREATE TABLE IF NOT EXISTS file_state_cursor(singleton INTEGER PRIMARY KEY,sequence INTEGER NOT NULL,checksum TEXT NOT NULL); INSERT OR IGNORE INTO file_state_cursor VALUES(1,0,'');")?;
            Ok(db)
        };
        let db = match open() {
            Ok(db) => db,
            Err(e) if directory.join("ready.json").exists() && e.chain().any(|cause|matches!(cause.downcast_ref::<rusqlite::Error>(),Some(rusqlite::Error::SqliteFailure(code,_)) if matches!(code.code,rusqlite::ErrorCode::DatabaseCorrupt|rusqlite::ErrorCode::NotADatabase))) => {
                let quarantine = library::create_directories(root,&Path::new(".mdt/quarantine").join(format!("{namespace}-{}",hex::encode(rand::random::<[u8;8]>()))))?;
                for suffix in ["","-wal","-shm"] {
                    let name = format!("{filename}{suffix}");
                    let source = library::checked_path(root,Path::new(&name))?;
                    if source.exists() { std::fs::rename(source,quarantine.join(name))?; }
                }
                library::sync_directory(root)?;
                library::sync_directory(&quarantine)?;
                open()?
            }
            Err(e) => return Err(e),
        };
        let index = Self {
            db,
            directory,
            namespace,
            collections,
            poisoned: Cell::new(false),
        };
        index.initialize()?;
        index.capture()?;
        Ok(index)
    }

    fn lock(directory: &Path) -> Result<File> {
        let path = library::checked_path(directory, Path::new("writer.lock"))?;
        let mut options = File::options();
        options.create(true).truncate(false).read(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let lock = options.open(path)?;
        lock.lock_exclusive()
            .context("Lock private file-state writer")?;
        Ok(lock)
    }
    pub fn read(&self) -> Result<&Connection> {
        ensure!(
            !self.poisoned.get(),
            "Private file-state write interrupted; reopen to recover"
        );
        Ok(&self.db)
    }
    pub fn write<T>(&self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        self.read()?;
        let _guard = Self::lock(&self.directory)?;
        let tx = Transaction::new_unchecked(&self.db, TransactionBehavior::Immediate)?;
        tx.execute("UPDATE file_state_guard SET mode=2", [])?;
        self.replay(&tx)?;
        tx.execute("UPDATE file_state_guard SET mode=1", [])?;
        let result = f(&tx)?;
        let persist = (|| -> Result<()> {
            let mut changes = Vec::new();
            let mut bytes = 0;
            let mut stmt =
                tx.prepare("SELECT collection,removed,record FROM file_state_changes ORDER BY n")?;
            let rows = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, bool>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?;
            for row in rows {
                let (collection, delete, raw) = row?;
                let c = self.collection(&collection)?;
                let change = Self::change(c, delete, &raw)?;
                bytes += serde_json::to_vec(&change)?.len();
                ensure!(
                    bytes < MAX_RECORD - 4096,
                    "Private state transaction exceeds 32 MiB"
                );
                changes.push(change);
            }
            drop(stmt);
            if !changes.is_empty() {
                let next = self.append(Self::cursor(&tx)?, changes)?;
                Self::set_cursor(&tx, &next)?;
            }
            tx.execute("DELETE FROM file_state_changes", [])?;
            tx.execute("UPDATE file_state_guard SET mode=0", [])?;
            tx.commit()?;
            Ok(())
        })();
        if persist.is_err() {
            self.poisoned.set(true);
        }
        persist?;
        Ok(result)
    }
    fn collection(&self, name: &str) -> Result<&Collection> {
        self.collections
            .iter()
            .find(|c| c.name == name)
            .context("Unknown private record collection")
    }
    fn change(c: &Collection, delete: bool, raw: &str) -> Result<Change> {
        let mut record: BTreeMap<String, Value> = serde_json::from_str(raw)?;
        for column in c.json {
            if let Some(Value::String(raw)) = record.get(*column) {
                record.insert(
                    (*column).into(),
                    serde_json::json!({"json":serde_json::from_str::<Value>(raw)?}),
                );
            }
        }
        Ok(Change {
            collection: c.name.into(),
            delete,
            record,
        })
    }
    fn cursor(db: &Connection) -> Result<Cursor> {
        Ok(db.query_row(
            "SELECT sequence,checksum FROM file_state_cursor WHERE singleton=1",
            [],
            |r| {
                Ok(Cursor {
                    sequence: r.get::<_, i64>(0)? as u64,
                    checksum: r.get(1)?,
                })
            },
        )?)
    }
    fn set_cursor(db: &Connection, cursor: &Cursor) -> Result<()> {
        db.execute(
            "UPDATE file_state_cursor SET sequence=?,checksum=? WHERE singleton=1",
            params![cursor.sequence as i64, cursor.checksum],
        )?;
        Ok(())
    }
    fn path(&self, seq: u64) -> Result<PathBuf> {
        ensure!(
            (1..=MAX_SEQUENCE).contains(&seq),
            "Private state sequence limit exceeded"
        );
        library::checked_path(
            &self.directory,
            &Path::new("transactions")
                .join(format!("{:06}", seq / 1000))
                .join(format!("{seq:020}.json")),
        )
    }
    fn head(&self) -> Result<Cursor> {
        let path = library::checked_path(&self.directory, Path::new("head.json"))?;
        if !path.exists() {
            return Ok(Cursor::default());
        }
        Ok(serde_json::from_slice(&library::read_bounded(
            &path, 4096,
        )?)?)
    }
    fn record(&self, seq: u64) -> Result<Sealed> {
        let sealed: Sealed =
            serde_json::from_slice(&library::read_bounded(&self.path(seq)?, MAX_RECORD)?)?;
        ensure!(
            sealed.record.format == "mdt.state.transaction.v1"
                && sealed.record.namespace == self.namespace
                && sealed.record.sequence == seq,
            "Invalid private state transaction"
        );
        ensure!(
            hex::encode(Sha256::digest(serde_jcs::to_vec(&sealed.record)?)) == sealed.checksum,
            "Private state transaction checksum mismatch at {seq}"
        );
        Ok(sealed)
    }
    fn append(&self, previous: Cursor, changes: Vec<Change>) -> Result<Cursor> {
        let record = Record {
            format: "mdt.state.transaction.v1".into(),
            namespace: self.namespace.into(),
            sequence: previous.sequence + 1,
            previous: previous.checksum,
            changes,
        };
        let checksum = hex::encode(Sha256::digest(serde_jcs::to_vec(&record)?));
        let cursor = Cursor {
            sequence: record.sequence,
            checksum: checksum.clone(),
        };
        let bytes = serde_json::to_vec(&Sealed { record, checksum })?;
        ensure!(
            bytes.len() <= MAX_RECORD,
            "Private state transaction exceeds 32 MiB"
        );
        let path = self.path(cursor.sequence)?;
        library::create_directories(
            &self.directory,
            path.parent().unwrap().strip_prefix(&self.directory)?,
        )?;
        library::atomic_write(&path, &bytes, false)?;
        library::atomic_write(
            &self.directory.join("head.json"),
            &serde_json::to_vec(&cursor)?,
            true,
        )?;
        Ok(cursor)
    }
    fn apply(&self, db: &Connection, change: &Change) -> Result<()> {
        let c = self.collection(&change.collection)?;
        let columns = if change.delete {
            &c.columns[..c.keys]
        } else {
            c.columns
        };
        ensure!(
            change.record.len() == columns.len()
                && columns.iter().all(|name| change.record.contains_key(*name)),
            "Invalid private state record fields"
        );
        let values = columns
            .iter()
            .map(|name| {
                let value = &change.record[*name];
                Ok(match value {
                    Value::Null => rusqlite::types::Value::Null,
                    Value::String(s) => rusqlite::types::Value::Text(s.clone()),
                    Value::Number(n) => rusqlite::types::Value::Integer(
                        n.as_i64().context("Invalid private record integer")?,
                    ),
                    Value::Object(v)
                        if c.json.contains(name) && v.len() == 1 && v.contains_key("json") =>
                    {
                        rusqlite::types::Value::Text(serde_json::to_string(&v["json"])?)
                    }
                    _ => anyhow::bail!("Invalid private record value"),
                })
            })
            .collect::<Result<Vec<_>>>()?;
        if change.delete {
            let predicate = columns
                .iter()
                .map(|name| format!("{name}=?"))
                .collect::<Vec<_>>()
                .join(" AND ");
            db.execute(
                &format!("DELETE FROM {} WHERE {predicate}", c.name),
                rusqlite::params_from_iter(values),
            )?;
        } else {
            let assignments = c.columns[c.keys..]
                .iter()
                .map(|name| format!("{name}=excluded.{name}"))
                .collect::<Vec<_>>()
                .join(",");
            let conflict = if assignments.is_empty() {
                "DO NOTHING".into()
            } else {
                format!("DO UPDATE SET {assignments}")
            };
            let placeholders = vec!["?"; columns.len()].join(",");
            db.execute(
                &format!(
                    "INSERT INTO {}({}) VALUES({placeholders}) ON CONFLICT({}) {conflict}",
                    c.name,
                    columns.join(","),
                    columns[..c.keys].join(",")
                ),
                rusqlite::params_from_iter(values),
            )?;
        }
        Ok(())
    }
    fn replay(&self, db: &Connection) -> Result<()> {
        let expected = self.head()?;
        let mut cursor = Self::cursor(db)?;
        ensure!(
            cursor.sequence <= MAX_SEQUENCE && expected.sequence <= MAX_SEQUENCE,
            "Invalid private state cursor"
        );
        if cursor.sequence > 0 {
            ensure!(
                self.record(cursor.sequence)?.checksum == cursor.checksum,
                "Private index cursor differs from files"
            );
        }
        if cursor.sequence == expected.sequence {
            ensure!(
                cursor.checksum == expected.checksum,
                "Private state head checksum mismatch"
            );
        }
        loop {
            if cursor.sequence == MAX_SEQUENCE {
                break;
            }
            let next = cursor.sequence + 1;
            if !self.path(next)?.exists() {
                ensure!(
                    cursor.sequence >= expected.sequence,
                    "Private state history is incomplete at {next}"
                );
                break;
            }
            let sealed = self.record(next)?;
            ensure!(
                sealed.record.previous == cursor.checksum,
                "Private state chain mismatch at {next}"
            );
            if next == expected.sequence {
                ensure!(
                    sealed.checksum == expected.checksum,
                    "Private state head checksum mismatch"
                );
            }
            for change in &sealed.record.changes {
                self.apply(db, change)?;
            }
            cursor = Cursor {
                sequence: next,
                checksum: sealed.checksum,
            };
            Self::set_cursor(db, &cursor)?;
        }
        if cursor != expected {
            library::atomic_write(
                &self.directory.join("head.json"),
                &serde_json::to_vec(&cursor)?,
                true,
            )?;
        }
        Ok(())
    }
    fn initialize(&self) -> Result<()> {
        let ready_path = library::checked_path(&self.directory, Path::new("ready.json"))?;
        let schema = hex::encode(Sha256::digest(serde_jcs::to_vec(&self.collections)?));
        let migration_path = library::checked_path(&self.directory, Path::new("migration.json"))?;
        let tx = Transaction::new_unchecked(&self.db, TransactionBehavior::Immediate)?;
        if ready_path.exists() {
            let ready: Ready = serde_json::from_slice(&library::read_bounded(&ready_path, 4096)?)?;
            ensure!(
                ready.format == "mdt.state.v1"
                    && ready.namespace == self.namespace
                    && ready.schema == schema
                    && ready.collections == serde_json::to_value(self.collections)?,
                "Unsupported private state schema"
            );
            self.replay(&tx)?;
        } else {
            ensure!(
                migration_path.exists()
                    || (!self.directory.join("head.json").exists()
                        && !self.directory.join("transactions").exists()),
                "Private state manifest is missing; restore ready.json rather than promoting a cache"
            );
            if !migration_path.exists() {
                library::atomic_write(
                    &migration_path,
                    b"{\"format\":\"mdt.state.migration.v1\"}",
                    false,
                )?;
            }
            // Legacy migration: immutable bounded snapshots first, marker last. A crash
            // retries idempotent snapshots while the original database remains intact.
            let mut cursor = self.head()?;
            while cursor.sequence < MAX_SEQUENCE && self.path(cursor.sequence + 1)?.exists() {
                let record = self.record(cursor.sequence + 1)?;
                ensure!(
                    record.record.previous == cursor.checksum,
                    "Interrupted migration chain mismatch"
                );
                cursor = Cursor {
                    sequence: record.record.sequence,
                    checksum: record.checksum,
                };
            }
            let mut changes = Vec::new();
            let mut bytes = 0;
            for c in self.collections {
                let fields = c
                    .columns
                    .iter()
                    .map(|name| format!("'{name}',{name}"))
                    .collect::<Vec<_>>()
                    .join(",");
                let mut stmt = tx.prepare(&format!(
                    "SELECT json_object({fields}) FROM {} ORDER BY {}",
                    c.name,
                    c.columns[..c.keys].join(",")
                ))?;
                for raw in stmt.query_map([], |r| r.get::<_, String>(0))? {
                    let change = Self::change(c, false, &raw?)?;
                    bytes += serde_json::to_vec(&change)?.len();
                    changes.push(change);
                    if bytes >= 1024 * 1024 {
                        cursor = self.append(cursor, std::mem::take(&mut changes))?;
                        bytes = 0;
                    }
                }
            }
            if !changes.is_empty() {
                cursor = self.append(cursor, changes)?;
            }
            Self::set_cursor(&tx, &cursor)?;
            library::atomic_write(
                &self.directory.join("head.json"),
                &serde_json::to_vec(&cursor)?,
                true,
            )?;
            library::atomic_write(
                &ready_path,
                &serde_json::to_vec(&Ready {
                    format: "mdt.state.v1".into(),
                    namespace: self.namespace.into(),
                    schema,
                    collections: serde_json::to_value(self.collections)?,
                })?,
                false,
            )?;
        }
        tx.commit()?;
        if migration_path.exists() {
            std::fs::remove_file(migration_path)?;
            library::sync_directory(&self.directory)?;
        }
        Ok(())
    }
    fn capture(&self) -> Result<()> {
        self.db.execute_batch("CREATE TEMP TABLE file_state_guard(mode INTEGER NOT NULL); INSERT INTO file_state_guard VALUES(0); CREATE TEMP TABLE file_state_changes(n INTEGER PRIMARY KEY,collection TEXT,removed INTEGER,record TEXT);")?;
        for c in self.collections {
            for (event, prefix, delete) in [
                ("INSERT", "NEW", false),
                ("UPDATE", "NEW", false),
                ("DELETE", "OLD", true),
            ] {
                let columns = if delete {
                    &c.columns[..c.keys]
                } else {
                    c.columns
                };
                let fields = columns
                    .iter()
                    .map(|name| format!("'{name}',{prefix}.{name}"))
                    .collect::<Vec<_>>()
                    .join(",");
                if event == "UPDATE" {
                    let changed = c.columns[..c.keys]
                        .iter()
                        .map(|key| format!("OLD.{key} IS NOT NEW.{key}"))
                        .collect::<Vec<_>>()
                        .join(" OR ");
                    self.db.execute_batch(&format!("CREATE TEMP TRIGGER immutable_key_{} BEFORE UPDATE ON main.{} WHEN {changed} BEGIN SELECT RAISE(ABORT,'Record keys are immutable; delete and insert'); END;",c.name,c.name))?;
                }
                self.db.execute_batch(&format!("CREATE TEMP TRIGGER file_guard_{}_{event} BEFORE {event} ON main.{} BEGIN SELECT RAISE(ABORT,'Use a file-backed transaction') WHERE (SELECT mode FROM file_state_guard)=0; END;
                    CREATE TEMP TRIGGER file_capture_{}_{event} AFTER {event} ON main.{} WHEN (SELECT mode FROM file_state_guard)=1 BEGIN INSERT INTO file_state_changes(collection,removed,record) VALUES('{}',{},json_object({fields})); END;",c.name,c.name,c.name,c.name,c.name,i32::from(delete)))?;
            }
        }
        Ok(())
    }
    /// Rebuild in one transaction; readers see the old complete index or the new one.
    pub fn rebuild(&self) -> Result<()> {
        self.read()?;
        let _guard = Self::lock(&self.directory)?;
        let tx = Transaction::new_unchecked(&self.db, TransactionBehavior::Immediate)?;
        tx.execute("UPDATE file_state_guard SET mode=2", [])?;
        for c in self.collections.iter().rev() {
            tx.execute(&format!("DELETE FROM {}", c.name), [])?;
        }
        Self::set_cursor(&tx, &Cursor::default())?;
        self.replay(&tx)?;
        tx.execute("UPDATE file_state_guard SET mode=0", [])?;
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SCHEMA: &str =
        "CREATE TABLE IF NOT EXISTS entries(id TEXT PRIMARY KEY,data TEXT NOT NULL);";
    const COLLECTIONS: &[Collection] = &[Collection {
        name: "entries",
        columns: &["id", "data"],
        keys: 1,
        json: &["data"],
    }];
    fn open(root: &Path) -> Result<FileIndex> {
        FileIndex::open(root, "fixture", "fixture.sqlite", SCHEMA, COLLECTIONS)
    }
    fn put(index: &FileIndex, key: &str, value: &str) -> Result<()> {
        index.write(|db| {
            db.execute(
                "INSERT INTO entries VALUES(?,?) ON CONFLICT(id) DO UPDATE SET data=excluded.data",
                params![key, serde_json::to_string(value)?],
            )?;
            Ok(())
        })
    }
    fn get(index: &FileIndex, key: &str) -> String {
        index
            .read()
            .unwrap()
            .query_row("SELECT data FROM entries WHERE id=?", [key], |r| r.get(0))
            .unwrap()
    }
    fn remove_cache(root: &Path) {
        for suffix in ["", "-wal", "-shm"] {
            let path = root.join(format!("fixture.sqlite{suffix}"));
            if path.exists() {
                std::fs::remove_file(path).unwrap();
            }
        }
    }
    #[test]
    fn migration_tombstones_and_cache_loss_preserve_files_as_authority() {
        let root = tempfile::tempdir().unwrap();
        let db = Connection::open(root.path().join("fixture.sqlite")).unwrap();
        db.execute_batch(SCHEMA).unwrap();
        db.execute(
            "INSERT INTO entries VALUES('legacy','{\"nested\":true}')",
            [],
        )
        .unwrap();
        drop(db);
        let index = open(root.path()).unwrap();
        assert_eq!(get(&index, "legacy"), "{\"nested\":true}");
        let first = index.record(1).unwrap();
        assert_eq!(
            first.record.changes[0].record["data"]["json"]["nested"],
            true
        );
        put(&index, "later", "New data").unwrap();
        index
            .write(|db| {
                db.execute("DELETE FROM entries WHERE id='legacy'", [])?;
                Ok(())
            })
            .unwrap();
        assert!(
            index
                .read()
                .unwrap()
                .execute("DELETE FROM entries", [])
                .is_err()
        );
        drop(index);
        remove_cache(root.path());
        let index = open(root.path()).unwrap();
        assert_eq!(get(&index, "later"), "\"New data\"");
        assert_eq!(
            index
                .read()
                .unwrap()
                .query_row("SELECT count(*) FROM entries", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            1
        );
        // A corrupted projection value cannot override the records during rebuild.
        let cache = Connection::open(root.path().join("fixture.sqlite")).unwrap();
        cache
            .execute("UPDATE entries SET data='\"Wrong cache value\"'", [])
            .unwrap();
        drop(cache);
        index.rebuild().unwrap();
        assert_eq!(get(&index, "later"), "\"New data\"");
    }
    #[test]
    fn durable_record_recovers_after_projection_commit_failure() {
        let root = tempfile::tempdir().unwrap();
        let index = open(root.path()).unwrap();
        index.db.execute_batch("CREATE TEMP TRIGGER fail_cursor BEFORE UPDATE ON file_state_cursor BEGIN SELECT RAISE(ABORT,'injected commit failure'); END;").unwrap();
        assert!(put(&index, "survives", "Committed to files").is_err());
        assert!(index.read().is_err());
        drop(index);
        let recovered = open(root.path()).unwrap();
        assert_eq!(get(&recovered, "survives"), "\"Committed to files\"");
        drop(recovered);
        remove_cache(root.path());
        assert_eq!(
            get(&open(root.path()).unwrap(), "survives"),
            "\"Committed to files\""
        );
    }
    #[test]
    fn failed_domain_change_rolls_back_and_multiple_handles_serialize() {
        let root = tempfile::tempdir().unwrap();
        let first = open(root.path()).unwrap();
        let second = open(root.path()).unwrap();
        let before = first.head().unwrap();
        assert!(
            first
                .write(|db| -> Result<()> {
                    db.execute("INSERT INTO entries VALUES('failed','null')", [])?;
                    anyhow::bail!("validation failed")
                })
                .is_err()
        );
        assert!(first.head().unwrap() == before);
        put(&first, "one", "one").unwrap();
        put(&second, "two", "two").unwrap();
        assert_eq!(get(&first, "two"), "\"two\"");
        assert_eq!(get(&second, "one"), "\"one\"");
    }
    #[test]
    fn missing_manifest_cannot_promote_a_cache_and_keys_cannot_mutate() {
        let root = tempfile::tempdir().unwrap();
        let index = open(root.path()).unwrap();
        put(&index, "key", "source").unwrap();
        assert!(
            index
                .write(|db| {
                    db.execute("UPDATE entries SET id='different'", [])?;
                    Ok(())
                })
                .is_err()
        );
        assert_eq!(get(&index, "key"), "\"source\"");
        let ready = index.directory.join("ready.json");
        drop(index);
        std::fs::remove_file(ready).unwrap();
        assert!(
            open(root.path())
                .err()
                .unwrap()
                .to_string()
                .contains("manifest is missing")
        );
    }
    #[test]
    fn corrupt_cache_recovers_but_corrupt_source_fails_closed() {
        let root = tempfile::tempdir().unwrap();
        let index = open(root.path()).unwrap();
        put(&index, "one", "one").unwrap();
        let record = index.path(1).unwrap();
        drop(index);
        remove_cache(root.path());
        std::fs::write(root.path().join("fixture.sqlite"), b"not sqlite").unwrap();
        let index = open(root.path()).unwrap();
        assert_eq!(get(&index, "one"), "\"one\"");
        assert!(root.path().join(".mdt/quarantine").exists());
        drop(index);
        let mut contents: Value = serde_json::from_slice(&std::fs::read(&record).unwrap()).unwrap();
        contents["record"]["changes"][0]["record"]["data"]["json"] =
            Value::String("tampered".into());
        std::fs::write(record, serde_json::to_vec(&contents).unwrap()).unwrap();
        assert!(open(root.path()).is_err());
    }
}
