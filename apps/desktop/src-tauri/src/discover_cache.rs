//! Local reader preferences and derived labels. Keep this database out of the
//! public log, file replication, previews, and the tracker's discovery.sqlite.
use super::{AppState, CommandResult, blocking};
use anyhow::{Result, ensure};
use mdt_core::{document::valid_id, identity::private_directory, library::checked_path};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::BTreeMap, path::Path};
use tauri::State;

const DATABASE: &str = ".mdt/private/discover.sqlite";
const MAX_SETTINGS: usize = 1024 * 1024;
const MAX_BATCH: usize = 500;
const MAX_ANNOTATIONS: i64 = 20_000;

// The cache accepts compact findings, never a document or a model conversation.
#[derive(Deserialize, Serialize, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Annotation {
    intents: Vec<String>,
    topics: Vec<String>,
    #[serde(default)]
    evidence: BTreeMap<String, String>,
}
type Annotations = BTreeMap<String, Annotation>;

impl Annotation {
    fn encode(&self) -> Result<String> {
        ensure!(
            self.intents.len() <= 16
                && self.topics.len() <= 16
                && self.evidence.len() <= 10
                && self
                    .intents
                    .iter()
                    .chain(&self.topics)
                    .chain(self.evidence.keys())
                    .all(|s| !s.trim().is_empty() && s.chars().count() <= 64)
                && self.evidence.values().all(|s| s.chars().count() <= 200),
            "Invalid Discover labels or evidence"
        );
        let json = serde_json::to_string(self)?;
        ensure!(json.len() <= 8192, "Discover annotation exceeds 8 KiB");
        Ok(json)
    }
}

fn check_keys<'a>(
    method: &str,
    version: &str,
    ids: impl ExactSizeIterator<Item = &'a String>,
) -> Result<()> {
    ensure!(
        [method, version]
            .iter()
            .all(|s| !s.trim().is_empty() && s.len() <= 128),
        "Invalid classifier method or version"
    );
    ensure!(
        ids.len() <= MAX_BATCH,
        "Discover accepts up to 500 posts at once"
    );
    for id in ids {
        ensure!(valid_id(id), "Invalid post ID");
    }
    Ok(())
}

fn open(root: &Path) -> Result<Connection> {
    // macOS aliases /var and /tmp. Resolve the selected profile itself before
    // enforcing SQLite's no-symlink rule on the path below it.
    let path = checked_path(&root.canonicalize()?, Path::new(DATABASE))?;
    private_directory(path.parent().expect("fixed database parent"))?;
    let db = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_CREATE
            | OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )?;
    db.execute_batch(
        "PRAGMA trusted_schema=OFF;
         PRAGMA secure_delete=ON;
         CREATE TABLE IF NOT EXISTS settings (
             id INTEGER PRIMARY KEY CHECK(id=1), data TEXT NOT NULL
         );
         CREATE TABLE IF NOT EXISTS annotations (
             post TEXT NOT NULL, method TEXT NOT NULL, version TEXT NOT NULL,
             data TEXT NOT NULL, UNIQUE(post,method,version)
         );",
    )?;
    Ok(db)
}

fn settings(db: &mut Connection) -> Result<Option<Value>> {
    let data: Option<String> = db
        .query_row("SELECT data FROM settings WHERE id=1", [], |r| r.get(0))
        .optional()?;
    Ok(data.map(|json| serde_json::from_str(&json)).transpose()?)
}

fn save_settings(db: &Connection, value: &Value) -> Result<()> {
    ensure!(value.is_object(), "Discover settings must be an object");
    let data = serde_json::to_string(value)?;
    ensure!(data.len() <= MAX_SETTINGS, "Discover settings exceed 1 MiB");
    db.execute("INSERT OR REPLACE INTO settings VALUES(1,?1)", [&data])?;
    Ok(())
}

fn lookup(db: &mut Connection, method: &str, version: &str, ids: &[String]) -> Result<Annotations> {
    check_keys(method, version, ids.iter())?;
    let tx = db.transaction()?;
    let mut result = Annotations::new();
    let mut stmt =
        tx.prepare("SELECT data FROM annotations WHERE post=?1 AND method=?2 AND version=?3")?;
    for id in ids {
        let row: Option<String> = stmt
            .query_row(params![id, method, version], |r| r.get(0))
            .optional()?;
        if let Some(json) = row {
            result.insert(id.clone(), serde_json::from_str(&json)?);
        }
    }
    Ok(result)
}

fn save_annotations(
    db: &mut Connection,
    method: &str,
    version: &str,
    entries: &Annotations,
) -> Result<()> {
    check_keys(method, version, entries.keys())?;
    let tx = db.transaction()?;
    {
        let mut stmt = tx.prepare(
            "INSERT OR REPLACE INTO annotations(post,method,version,data) VALUES(?1,?2,?3,?4)",
        )?;
        for (id, annotation) in entries {
            stmt.execute(params![id, method, version, annotation.encode()?])?;
        }
    }
    // REPLACE allocates a fresh rowid, so a corrected entry is retained as new.
    tx.execute(
        "DELETE FROM annotations WHERE rowid <=
         (SELECT rowid FROM annotations ORDER BY rowid DESC LIMIT 1 OFFSET ?1)",
        [MAX_ANNOTATIONS],
    )?;
    tx.commit()?;
    Ok(())
}

fn reset(db: &mut Connection) -> Result<()> {
    let tx = db.transaction()?;
    tx.execute_batch("DELETE FROM settings; DELETE FROM annotations;")?;
    tx.commit()?;
    Ok(())
}

async fn run<T: Send + 'static>(
    state: State<'_, AppState>,
    f: impl FnOnce(&mut Connection) -> Result<T> + Send + 'static,
) -> CommandResult<T> {
    let root = state.store.root().to_path_buf();
    blocking(move || f(&mut open(&root)?)).await
}

#[tauri::command]
pub(super) async fn discover_settings(state: State<'_, AppState>) -> CommandResult<Option<Value>> {
    run(state, settings).await
}

#[tauri::command]
pub(super) async fn discover_save_settings(
    state: State<'_, AppState>,
    settings: Value,
) -> CommandResult<()> {
    run(state, move |db| save_settings(db, &settings)).await
}

#[tauri::command]
pub(super) async fn discover_annotations(
    state: State<'_, AppState>,
    ids: Vec<String>,
    method: String,
    version: String,
) -> CommandResult<Annotations> {
    run(state, move |db| lookup(db, &method, &version, &ids)).await
}

#[tauri::command]
pub(super) async fn discover_save_annotations(
    state: State<'_, AppState>,
    entries: Annotations,
    method: String,
    version: String,
) -> CommandResult<()> {
    run(state, move |db| {
        save_annotations(db, &method, &version, &entries)
    })
    .await
}

#[tauri::command]
pub(super) async fn discover_reset(state: State<'_, AppState>) -> CommandResult<()> {
    run(state, reset).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn annotation() -> Annotation {
        serde_json::from_value(json!({"intents":["ask"],"topics":["music"]})).unwrap()
    }

    #[test]
    fn profile_and_classifier_isolation_survive_reopening() -> Result<()> {
        let a = tempfile::tempdir()?;
        let b = tempfile::tempdir()?;
        let ids = ["a".repeat(64), "b".repeat(64)];
        let entries = Annotations::from([(ids[0].clone(), annotation())]);
        let prefs = json!({"interests":["music"],"learn":true});
        let mut db = open(a.path())?;
        save_settings(&db, &prefs)?;
        save_annotations(&mut db, "rules", "v1", &entries)?;
        drop(db);
        let mut other = open(b.path())?;
        assert_eq!(settings(&mut other)?, None);
        assert!(lookup(&mut other, "rules", "v1", &ids)?.is_empty());
        let mut db = open(a.path())?;
        assert_eq!(settings(&mut db)?, Some(prefs));
        assert_eq!(lookup(&mut db, "rules", "v1", &ids)?, entries);
        assert!(lookup(&mut db, "rules", "v2", &ids)?.is_empty());
        assert!(lookup(&mut db, "local", "v1", &ids)?.is_empty());
        reset(&mut db)?;
        assert_eq!(settings(&mut db)?, None);
        assert!(lookup(&mut db, "rules", "v1", &ids)?.is_empty());
        Ok(())
    }

    #[test]
    fn reject_invalid_inputs_without_partial_writes() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut db = open(dir.path())?;
        let ids = ["a".repeat(64), "b".repeat(64)];
        assert!(
            serde_json::from_value::<Annotation>(json!({
                "intents":[],"topics":[],"body":"private post"
            }))
            .is_err()
        );
        let mut bad = annotation();
        bad.evidence.insert("ask".into(), "a".repeat(201));
        let entries = Annotations::from([(ids[0].clone(), annotation()), (ids[1].clone(), bad)]);
        assert!(save_annotations(&mut db, "rules", "v1", &entries).is_err());
        assert!(lookup(&mut db, "rules", "v1", &ids)?.is_empty());
        assert!(lookup(&mut db, "rules", "v1", &["invalid".into()]).is_err());
        assert!(lookup(&mut db, "rules", "v1", &vec![ids[0].clone(); MAX_BATCH + 1]).is_err());
        assert!(lookup(&mut db, "", "v1", &ids).is_err());
        assert!(save_settings(&db, &json!({"value":"a".repeat(MAX_SETTINGS)})).is_err());
        assert_eq!(settings(&mut db)?, None);
        Ok(())
    }

    #[test]
    fn replacing_a_label_refreshes_its_retention() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut db = open(dir.path())?;
        db.execute(
            "WITH RECURSIVE ids(n) AS (VALUES(1) UNION ALL SELECT n+1 FROM ids WHERE n < ?1)
             INSERT INTO annotations SELECT printf('%064x',n),'rules','v1',?2 FROM ids",
            params![MAX_ANNOTATIONS, annotation().encode()?],
        )?;
        let ids = [format!("{:064x}", 1), format!("{:064x}", 2), "a".repeat(64)];
        let mut correction = annotation();
        correction.intents = vec!["offer".into()];
        let entries =
            Annotations::from([(ids[0].clone(), correction), (ids[2].clone(), annotation())]);
        save_annotations(&mut db, "rules", "v1", &entries)?;
        assert_eq!(lookup(&mut db, "rules", "v1", &ids)?, entries);
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn refuses_cross_profile_link() -> Result<()> {
        let a = tempfile::tempdir()?;
        let b = tempfile::tempdir()?;
        drop(open(a.path())?);
        private_directory(&b.path().join(".mdt/private"))?;
        std::os::unix::fs::symlink(a.path().join(DATABASE), b.path().join(DATABASE))?;
        assert!(open(b.path()).is_err());
        Ok(())
    }
}
