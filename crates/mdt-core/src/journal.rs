//! Private, checksummed transaction journal. Only allowlisted rows are replayed.
//! Document bodies live in signed Markdown, never as executable SQL in this log.
use crate::{
    BlobStore, Document, Store,
    library::{self, Report},
};
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, Transaction, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

const ROOT: &str = ".mdt/state/journal";
const MAX_RECORD: usize = 4 * 1024 * 1024;
const MAX_RECORDS: u64 = 2_000_000;
struct Table {
    name: &'static str,
    columns: &'static [&'static str],
    keys: usize,
    post_column: Option<usize>,
}
const TABLES: &[Table] = &[
    Table {
        name: "settings",
        columns: &["key", "value"],
        keys: 1,
        post_column: None,
    },
    Table {
        name: "posts",
        columns: &["id"],
        keys: 1,
        post_column: None,
    },
    Table {
        name: "public_log",
        columns: &["seq", "post_id"],
        keys: 1,
        post_column: Some(1),
    },
    Table {
        name: "public_media",
        columns: &["hash", "size"],
        keys: 1,
        post_column: None,
    },
    Table {
        name: "circles",
        columns: &["owner", "id", "label", "sequence", "active"],
        keys: 2,
        post_column: None,
    },
    Table {
        name: "circle_addresses",
        columns: &["author", "address"],
        keys: 1,
        post_column: None,
    },
    Table {
        name: "circle_people",
        columns: &["owner", "id", "author", "name"],
        keys: 3,
        post_column: None,
    },
    Table {
        name: "circle_info",
        columns: &["owner", "id", "handle"],
        keys: 2,
        post_column: None,
    },
    Table {
        name: "circle_admins",
        columns: &["id"],
        keys: 1,
        post_column: None,
    },
    Table {
        name: "forgotten_device_grants",
        columns: &["nonce"],
        keys: 1,
        post_column: None,
    },
    Table {
        name: "device_links",
        columns: &[
            "account",
            "device",
            "grant_code",
            "revision",
            "pending",
            "slot",
        ],
        keys: 2,
        post_column: None,
    },
    Table {
        name: "circle_outgoing",
        columns: &["slot", "revision", "data"],
        keys: 1,
        post_column: None,
    },
    Table {
        name: "connect_private",
        columns: &["author", "revision", "sealed"],
        keys: 1,
        post_column: None,
    },
    Table {
        name: "connect_inbox",
        columns: &["author", "kind", "revision", "expires", "id", "sealed"],
        keys: 2,
        post_column: None,
    },
    Table {
        name: "connect_sent",
        columns: &[
            "author",
            "kind",
            "revision",
            "slot",
            "expires",
            "automatic",
            "shares",
            "follows",
        ],
        keys: 2,
        post_column: None,
    },
    Table {
        name: "circle_preferences",
        columns: &["owner", "id", "revision", "active"],
        keys: 2,
        post_column: None,
    },
    Table {
        name: "circle_members",
        columns: &["id", "recipient", "sequence", "active"],
        keys: 2,
        post_column: None,
    },
    Table {
        name: "follows",
        columns: &["author", "name"],
        keys: 1,
        post_column: None,
    },
    Table {
        name: "blocked",
        columns: &["author"],
        keys: 1,
        post_column: None,
    },
    Table {
        name: "outbox",
        columns: &["post_id", "destination", "status", "detail"],
        keys: 2,
        post_column: Some(0),
    },
    Table {
        name: "imports",
        columns: &["platform", "account", "source_id", "post_id"],
        keys: 3,
        post_column: Some(3),
    },
    Table {
        name: "publish_requests",
        columns: &["key", "fingerprint", "post_id"],
        keys: 1,
        post_column: Some(2),
    },
    Table {
        name: "peer_cursors",
        columns: &["peer", "cursor"],
        keys: 1,
        post_column: None,
    },
    Table {
        name: "social_outbox",
        columns: &[
            "post_id", "platform", "account", "payload", "status", "detail", "url", "attempts",
        ],
        keys: 2,
        post_column: Some(0),
    },
];

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Change {
    table: String,
    delete: bool,
    values: Vec<Value>,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    version: u8,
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
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Cursor {
    sequence: u64,
    checksum: String,
}

fn directory(root: &Path) -> Result<PathBuf> {
    library::create_directories(root, Path::new(ROOT))
}
fn record_path(root: &Path, seq: u64) -> Result<PathBuf> {
    ensure!(
        seq > 0 && seq <= MAX_RECORDS,
        "Journal record limit reached"
    );
    library::checked_path(
        root,
        &PathBuf::from(ROOT)
            .join(format!("{:06}", seq / 1000))
            .join(format!("{seq:020}.json")),
    )
}
fn head(root: &Path) -> Result<Cursor> {
    let path = library::checked_path(root, &Path::new(ROOT).join("head.json"))?;
    if !path.exists() {
        return Ok(Cursor::default());
    }
    Ok(serde_json::from_slice(&library::read_bounded(
        &path, 4096,
    )?)?)
}
fn read_record(root: &Path, seq: u64) -> Result<Sealed> {
    let sealed: Sealed = serde_json::from_slice(&library::read_bounded(
        &record_path(root, seq)?,
        MAX_RECORD,
    )?)?;
    ensure!(
        sealed.record.version == 1 && sealed.record.sequence == seq,
        "Unsupported or misplaced journal record"
    );
    ensure!(
        hex::encode(Sha256::digest(serde_jcs::to_vec(&sealed.record)?)) == sealed.checksum,
        "Journal checksum mismatch at {seq}"
    );
    Ok(sealed)
}
fn cursor(db: &Connection) -> Result<Cursor> {
    Ok(db.query_row(
        "SELECT sequence,checksum FROM library_cursor WHERE singleton=1",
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
        "UPDATE library_cursor SET sequence=?,checksum=? WHERE singleton=1",
        params![cursor.sequence as i64, cursor.checksum],
    )?;
    Ok(())
}

fn append(root: &Path, previous: Cursor, changes: Vec<Change>) -> Result<Cursor> {
    let record = Record {
        version: 1,
        sequence: previous.sequence + 1,
        previous: previous.checksum,
        changes,
    };
    let checksum = hex::encode(Sha256::digest(serde_jcs::to_vec(&record)?));
    let result = Cursor {
        sequence: record.sequence,
        checksum: checksum.clone(),
    };
    let bytes = serde_json::to_vec(&Sealed { record, checksum })?;
    ensure!(
        bytes.len() <= MAX_RECORD,
        "Transaction exceeds durable journal size limit"
    );
    let path = record_path(root, result.sequence)?;
    library::create_directories(root, path.parent().unwrap().strip_prefix(root)?)?;
    library::atomic_write(&path, &bytes, false)?;
    library::atomic_write(
        &root.join(ROOT).join("head.json"),
        &serde_json::to_vec(&result)?,
        true,
    )?;
    Ok(result)
}

pub(crate) fn capture(db: &Connection) -> Result<()> {
    db.execute_batch("CREATE TEMP TABLE IF NOT EXISTS library_changes(n INTEGER PRIMARY KEY, tab TEXT NOT NULL, removed INTEGER NOT NULL, vals TEXT NOT NULL); DELETE FROM library_changes;")?;
    for t in TABLES {
        for (event, prefix, removed) in [
            ("INSERT", "NEW", 0),
            ("UPDATE", "NEW", 0),
            ("DELETE", "OLD", 1),
        ] {
            let fields = t
                .columns
                .iter()
                .map(|c| format!("{prefix}.{c}"))
                .collect::<Vec<_>>()
                .join(",");
            db.execute_batch(&format!("CREATE TEMP TRIGGER IF NOT EXISTS capture_{}_{} AFTER {event} ON main.{} BEGIN INSERT INTO library_changes(tab,removed,vals) VALUES('{}',{removed},json_array({fields})); END;", t.name, event, t.name, t.name))?;
        }
    }
    Ok(())
}
fn stop_capture(db: &Connection) -> Result<()> {
    for t in TABLES {
        for event in ["INSERT", "UPDATE", "DELETE"] {
            db.execute_batch(&format!(
                "DROP TRIGGER IF EXISTS temp.capture_{}_{event};",
                t.name
            ))?;
        }
    }
    Ok(())
}

fn retain_change(
    root: &Path,
    db: &Connection,
    mut change: Change,
    retained: &mut BTreeMap<String, PathBuf>,
) -> Result<Change> {
    let id = if change.table == "posts" && !change.delete {
        change.values.first()
    } else if change.table == "public_log" && !change.delete {
        change.values.get(1)
    } else {
        None
    };
    if let Some(id) = id.and_then(Value::as_str) {
        let path = if let Some(path) = retained.get(id) {
            path.clone()
        } else {
            let raw: String =
                db.query_row("SELECT data FROM posts WHERE id=?", [id], |r| r.get(0))?;
            use rusqlite::OptionalExtension;
            let mut post: Document = serde_json::from_str(&raw)?;
            if let Some(sig) = db
                .query_row(
                    "SELECT signature FROM pending_proofs WHERE post_id=?",
                    [id],
                    |r| r.get(0),
                )
                .optional()?
            {
                post.signature = sig;
            } else if post.signature.is_empty() {
                post = library::indexed_document(root, db, &post, id)?;
            }
            let public = db.query_row(
                "SELECT EXISTS(SELECT 1 FROM public_log WHERE post_id=?)",
                [id],
                |r| r.get(0),
            )?;
            let path = library::install(root, db, &post, public)?;
            retained.insert(id.into(), path.clone());
            path
        };
        db.execute("INSERT INTO post_files VALUES(?,?) ON CONFLICT(post_id) DO UPDATE SET path=excluded.path",params![id,path.to_string_lossy()])?;
        if change.table == "posts" {
            let observed: i64 = db.query_row(
                "SELECT added FROM proof_members WHERE post_id=?",
                [id],
                |row| row.get(0),
            )?;
            change
                .values
                .push(Value::String(path.to_string_lossy().into()));
            change.values.push(Value::from(observed));
        }
    }
    Ok(change)
}

/// The transaction already passed domain validation. Files and journal commit first.
pub(crate) fn commit(root: &Path, tx: Transaction<'_>) -> Result<()> {
    persist_transaction(root, &tx)?;
    tx.execute("DELETE FROM library_changes", [])?;
    tx.commit()?;
    Ok(())
}

fn persist_transaction(root: &Path, tx: &Transaction<'_>) -> Result<()> {
    let mut retained = BTreeMap::new();
    let changes = tx
        .prepare("SELECT tab,removed,vals FROM library_changes ORDER BY n")?
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, bool>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?
        .map(|row| {
            let (table, delete, values) = row?;
            retain_change(
                root,
                tx,
                Change {
                    table,
                    delete,
                    values: serde_json::from_str(&values)?,
                },
                &mut retained,
            )
        })
        .collect::<Result<Vec<_>>>()?;
    crate::archive::finish_pending(root, tx)?;
    if !changes.is_empty() {
        let next = append(root, cursor(tx)?, changes)?;
        set_cursor(tx, &next)?;
    }
    Ok(())
}

fn sql_value(value: &Value) -> Result<rusqlite::types::Value> {
    Ok(match value {
        Value::Null => rusqlite::types::Value::Null,
        Value::String(s) => rusqlite::types::Value::Text(s.clone()),
        Value::Number(n) => {
            rusqlite::types::Value::Integer(n.as_i64().context("Invalid journal integer")?)
        }
        _ => anyhow::bail!("Invalid journal scalar"),
    })
}

fn replay_change(
    root: &Path,
    db: &Connection,
    change: &Change,
    documents: Option<&BTreeMap<String, PathBuf>>,
    report: &mut Report,
) -> Result<()> {
    let t = TABLES
        .iter()
        .find(|t| t.name == change.table)
        .context("Unsupported journal table")?;
    if t.name == "posts" && !change.delete {
        ensure!(
            matches!(change.values.len(), 2 | 3),
            "Invalid post journal record"
        );
        let id = change.values[0].as_str().context("Invalid post ID")?;
        let relative = change.values[1].as_str().context("Invalid post path")?;
        let path = library::checked_path(root, Path::new(relative))?;
        let post = if let Some(documents) = documents {
            documents
                .get(id)
                .map(|path| library::read_post(path))
                .transpose()?
        } else {
            match library::read_post(&path) {
                Ok(p) => Some(p),
                Err(e) => {
                    report.issue(&path, e);
                    None
                }
            }
        };
        if let Some(post) = post {
            ensure!(post.id == id, "Journal post ID mismatch");
            ensure!(
                Path::new(relative) == library::relative_path(&post, true)
                    || Path::new(relative) == library::ordinary_path(&post, true)
                    || Path::new(relative) == library::legacy_path(&post, true)
                    || Path::new(relative) == library::legacy_path(&post, false),
                "Noncanonical journal post path"
            );
            Store::insert(db, &post)?;
            if let Some(time) = change.values.get(2) {
                let observed = time
                    .as_i64()
                    .filter(|t| *t > 0)
                    .context("Invalid local observation time")?;
                db.execute(
                    "UPDATE proof_members SET added=min(added,?) WHERE post_id=?",
                    params![observed, id],
                )?;
            }
            let source = documents.and_then(|paths| paths.get(id)).unwrap_or(&path);
            db.execute("INSERT INTO post_files VALUES(?,?) ON CONFLICT(post_id) DO UPDATE SET path=excluded.path",params![id,source.strip_prefix(root)?.to_string_lossy()])?;
        }
        return Ok(());
    }
    ensure!(
        change.values.len() == t.columns.len(),
        "Invalid journal column count"
    );
    // Public availability needs a verified file. Private delivery/idempotency state is
    // retained independently even when its document was lost, preventing a new send.
    if t.name == "public_log"
        && let Some(column) = t.post_column
    {
        let id = change.values[column]
            .as_str()
            .context("Invalid referenced ID")?;
        if !db.query_row("SELECT EXISTS(SELECT 1 FROM posts WHERE id=?)", [id], |r| {
            r.get::<_, bool>(0)
        })? {
            return Ok(());
        }
    }
    let values = change
        .values
        .iter()
        .map(sql_value)
        .collect::<Result<Vec<_>>>()?;
    if change.delete {
        let where_clause = t.columns[..t.keys]
            .iter()
            .map(|c| format!("{c}=?"))
            .collect::<Vec<_>>()
            .join(" AND ");
        db.execute(
            &format!("DELETE FROM {} WHERE {where_clause}", t.name),
            rusqlite::params_from_iter(&values[..t.keys]),
        )?;
    } else {
        let fields = t.columns.join(",");
        let placeholders = vec!["?"; t.columns.len()].join(",");
        let updates = t.columns[t.keys..]
            .iter()
            .map(|c| format!("{c}=excluded.{c}"))
            .collect::<Vec<_>>()
            .join(",");
        let conflict = if updates.is_empty() {
            "DO NOTHING".into()
        } else {
            format!("DO UPDATE SET {updates}")
        };
        db.execute(
            &format!(
                "INSERT INTO {}({fields}) VALUES({placeholders}) ON CONFLICT({}) {conflict}",
                t.name,
                t.columns[..t.keys].join(",")
            ),
            rusqlite::params_from_iter(values),
        )?;
    }
    Ok(())
}

fn replay(
    root: &Path,
    db: &mut Connection,
    documents: Option<&BTreeMap<String, PathBuf>>,
    report: &mut Report,
) -> Result<()> {
    let expected = head(root)?;
    let mut current = cursor(db)?;
    ensure!(current.sequence <= MAX_RECORDS, "Invalid journal cursor");
    if current.sequence > 0 {
        ensure!(
            read_record(root, current.sequence)?.checksum == current.checksum,
            "Index/journal cursor mismatch; rebuild required"
        );
    }
    loop {
        let next = current.sequence + 1;
        if !record_path(root, next)?.exists() {
            ensure!(
                current.sequence >= expected.sequence,
                "Journal is incomplete at record {next}"
            );
            break;
        }
        let sealed = read_record(root, next)?;
        ensure!(
            sealed.record.previous == current.checksum,
            "Journal chain mismatch at record {next}"
        );
        if next == expected.sequence {
            ensure!(
                sealed.checksum == expected.checksum,
                "Journal head checksum mismatch"
            );
        }
        let tx = db.transaction()?;
        for change in &sealed.record.changes {
            replay_change(root, &tx, change, documents, report)?;
        }
        current = Cursor {
            sequence: next,
            checksum: sealed.checksum,
        };
        set_cursor(&tx, &current)?;
        tx.commit()?;
    }
    if current.sequence != expected.sequence || current.checksum != expected.checksum {
        library::atomic_write(
            &root.join(ROOT).join("head.json"),
            &serde_json::to_vec(&current)?,
            true,
        )?;
    }
    Ok(())
}

/// Check the durable manifest before opening keys, replaying the journal or
/// writing a new index. A v4 cache may share the current signing key format.
pub(crate) fn check_profile_format(root: &Path) -> Result<()> {
    let path = library::checked_path(root, &Path::new(ROOT).join("ready.json"))?;
    if path.try_exists()? {
        let manifest: Value = serde_json::from_slice(&library::read_bounded(&path, 4096)?)?;
        ensure!(
            manifest["format"] == "mdt.library.v1"
                && manifest["document_format"] == crate::document::POST_FORMAT,
            "This profile uses an incompatible post format. Open it with its original reader and choose a fresh profile for MDT v5."
        );
    }
    Ok(())
}

pub(crate) fn initialize(root: &Path, db: &mut Connection) -> Result<()> {
    directory(root)?;
    db.execute_batch("CREATE TABLE IF NOT EXISTS library_cursor(singleton INTEGER PRIMARY KEY,sequence INTEGER NOT NULL,checksum TEXT NOT NULL); INSERT OR IGNORE INTO library_cursor VALUES(1,0,'');")?;
    let marker = root.join(ROOT).join("ready.json");
    let migration = root.join(ROOT).join("migration.json");
    if !marker.exists() {
        ensure!(
            migration.exists() || !root.join(ROOT).join("head.json").exists(),
            "Library manifest is missing; restore ready.json rather than promoting a cache"
        );
        if !migration.exists() {
            library::atomic_write(
                &migration,
                b"{\"format\":\"mdt.library.migration.v1\"}",
                false,
            )?;
        }

        // Migration is repeatable while the original profile remains locked. Incomplete
        // snapshots may be replayed twice; every snapshot row is an idempotent upsert.
        let mut last = head(root)?;
        while record_path(root, last.sequence + 1)?.exists() {
            let sealed = read_record(root, last.sequence + 1)?;
            ensure!(
                sealed.record.previous == last.checksum,
                "Incomplete migration journal chain"
            );
            last = Cursor {
                sequence: sealed.record.sequence,
                checksum: sealed.checksum,
            };
        }
        let mut pending = Vec::new();
        let mut retained = BTreeMap::new();
        let mut bytes = 0;
        for t in TABLES {
            let expression = format!("json_array({})", t.columns.join(","));
            let mut stmt = db.prepare(&format!(
                "SELECT {expression} FROM {} ORDER BY rowid",
                t.name
            ))?;
            let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
            for row in rows {
                let change = retain_change(
                    root,
                    db,
                    Change {
                        table: t.name.into(),
                        delete: false,
                        values: serde_json::from_str(&row?)?,
                    },
                    &mut retained,
                )?;
                bytes += serde_json::to_vec(&change)?.len();
                pending.push(change);
                if bytes > 1024 * 1024 {
                    last = append(root, last, std::mem::take(&mut pending))?;
                    bytes = 0;
                    retained.clear();
                }
            }
        }
        if !pending.is_empty() {
            last = append(root, last, pending)?;
        }
        set_cursor(db, &last)?;
        let manifest = serde_json::json!({
            "format": "mdt.library.v1",
            "document_format": crate::document::POST_FORMAT,
        });
        library::atomic_write(&marker, &serde_json::to_vec(&manifest)?, false)?;
    } else {
        let mut report = Report::default();
        replay(root, db, None, &mut report)?;
        if !report.invalid.is_empty() {
            library::atomic_write(
                &root.join(ROOT).join("recovery-report.json"),
                &serde_json::to_vec(&report)?,
                true,
            )?;
        }
    }
    if migration.exists() {
        std::fs::remove_file(migration)?;
        library::sync_directory(&root.join(ROOT))?;
    }
    capture(db)
}

pub(crate) fn rebuild(root: &Path, db: &mut Connection, blobs: &BlobStore) -> Result<Report> {
    let mut report = Report::default();
    let documents = library::scan(root, &mut report)?;
    let stage_dir = library::create_directories(root, Path::new(".mdt/tmp"))?;
    let stage = tempfile::NamedTempFile::new_in(stage_dir)?;
    let mut rebuilt = Connection::open(stage.path())?;
    Store::schema(&rebuilt)?;
    // This staging database is disposable; only the final index transaction needs fsync.
    rebuilt.execute_batch("PRAGMA synchronous=OFF;")?;
    rebuilt.execute_batch("CREATE TABLE library_cursor(singleton INTEGER PRIMARY KEY,sequence INTEGER NOT NULL,checksum TEXT NOT NULL); INSERT INTO library_cursor VALUES(1,0,'');")?;
    replay(root, &mut rebuilt, Some(&documents), &mut report)?;
    // Files arriving outside the application are indexed locally, never auto-published.
    let tx = rebuilt.transaction()?;
    for path in documents.values() {
        let post = library::read_post(path)?;
        Store::insert(&tx, &post)?;
        tx.execute("INSERT INTO post_files VALUES(?,?) ON CONFLICT(post_id) DO UPDATE SET path=excluded.path",params![post.id,path.strip_prefix(root)?.to_string_lossy()])?;
        for attachment in &post.metadata.attachments {
            let media = library::checked_path(
                path.parent().unwrap(),
                &Path::new("media").join(&attachment.hash),
            )?;
            if !crate::media::allowed_for(&tx, &post.id, attachment)? {
                report.missing_media += 1;
                report.issue(&media, "Public media missing");
                continue;
            }
            let result = if media.exists() {
                crate::portable::retain_media(blobs, &media, attachment)
            } else if blobs.available(attachment) {
                crate::portable::verify_media(&blobs.path(&attachment.hash)?, attachment)
            } else {
                Err(anyhow::anyhow!("Media missing"))
            };
            if let Err(e) = result {
                report.missing_media += 1;
                report.issue(&media, e);
                let blob = blobs.path(&attachment.hash)?;
                if blob.exists() && crate::portable::verify_media(&blob, attachment).is_err() {
                    library::quarantine_file(root, &blob, "blob")?;
                }
            }
        }
        if let Err(error) = library::materialize_media(root, &tx, &post, path) {
            report.issue(path, error);
        }
    }
    // A rebuilt public sequence has a new epoch: old peer cursors cannot skip files.
    tx.execute("INSERT INTO settings VALUES('sync_epoch',?) ON CONFLICT(key) DO UPDATE SET value=excluded.value", [hex::encode(rand::random::<[u8;16]>())])?;
    tx.commit()?;
    rebuilt.execute_batch("PRAGMA wal_checkpoint(TRUNCATE); PRAGMA journal_mode=DELETE;")?;
    report.indexed =
        rebuilt.query_row("SELECT count(*) FROM posts", [], |r| r.get::<_, i64>(0))? as usize;
    report.public = rebuilt.query_row("SELECT count(*) FROM public_log", [], |r| {
        r.get::<_, i64>(0)
    })? as usize;
    drop(rebuilt);
    stop_capture(db)?;
    let replacement = (|| -> Result<()> {
        db.execute(
            "ATTACH DATABASE ? AS rebuilt",
            [stage.path().to_string_lossy().as_ref()],
        )?;
        db.execute_batch("PRAGMA foreign_keys=OFF;")?;
        let tx = db.transaction()?;
        for t in TABLES.iter().rev() {
            tx.execute(&format!("DELETE FROM {}", t.name), [])?;
        }
        tx.execute("DELETE FROM attachments", [])?;
        tx.execute("DELETE FROM post_files", [])?;
        tx.execute("DELETE FROM proof_cursors", [])?;
        for table in ["proof_members", "proof_events"] {
            tx.execute(&format!("DELETE FROM {table}"), [])?;
            tx.execute(
                &format!("INSERT INTO {table} SELECT * FROM rebuilt.{table}"),
                [],
            )?;
        }
        for table in [
            "revision_edges",
            "revision_dependencies",
            "revision_nodes",
            "post_audiences",
        ] {
            tx.execute(&format!("DELETE FROM {table}"), [])?;
        }
        tx.execute("UPDATE usage SET posts=0,bytes=0", [])?;
        for t in TABLES {
            tx.execute(
                &format!("INSERT INTO {} SELECT * FROM rebuilt.{}", t.name, t.name),
                [],
            )?;
        }
        tx.execute(
            "INSERT INTO post_files SELECT * FROM rebuilt.post_files",
            [],
        )?;
        tx.execute(
            "INSERT INTO attachments SELECT * FROM rebuilt.attachments",
            [],
        )?;
        for table in [
            "revision_nodes",
            "revision_edges",
            "revision_dependencies",
            "post_audiences",
        ] {
            tx.execute(
                &format!("INSERT INTO {table} SELECT * FROM rebuilt.{table}"),
                [],
            )?;
        }
        tx.execute("UPDATE library_cursor SET sequence=(SELECT sequence FROM rebuilt.library_cursor),checksum=(SELECT checksum FROM rebuilt.library_cursor)", [])?;
        tx.commit()?;
        Ok(())
    })();
    let _ = db.execute_batch("DETACH DATABASE rebuilt; PRAGMA foreign_keys=ON;");
    capture(db)?;
    replacement?;
    library::atomic_write(
        &root.join(ROOT).join("rebuild-report.json"),
        &serde_json::to_vec(&report)?,
        true,
    )?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn journal_commit_survives_a_rolled_back_index_transaction() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let post = Document::create(
            store.identity(),
            "Author",
            "Survive crash".into(),
            None,
            None,
        )
        .unwrap();
        {
            let mut db = store.connection().unwrap();
            let tx = db.transaction().unwrap();
            Store::insert(&tx, &post).unwrap();
            store.publish_local(&tx, &post).unwrap();
            tx.execute(
                "INSERT INTO publish_requests VALUES('request',?,?)",
                params!["b".repeat(64), post.id],
            )
            .unwrap();
            persist_transaction(root.path(), &tx).unwrap();
            // Simulates losing power after journal fsync, before SQLite commit.
            drop(tx);
        }
        drop(store);
        let recovered = Store::open(root.path()).unwrap();
        assert_eq!(recovered.get(&post.id).unwrap().unwrap(), post);
        assert_eq!(recovered.public_page(0).unwrap().posts.len(), 1);
        assert_eq!(
            recovered
                .published_request("request", &"b".repeat(64))
                .unwrap()
                .unwrap(),
            post
        );
        drop(recovered);
        assert_eq!(
            Store::open(root.path())
                .unwrap()
                .public_page(0)
                .unwrap()
                .posts
                .len(),
            1
        );
    }
}
