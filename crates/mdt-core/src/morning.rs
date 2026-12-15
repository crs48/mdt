//! A private, rebuildable head plus pinned, keyset-paginated reading windows.
use crate::{Document, FeedCursor, FeedPage, Store, directory, now, store::FeedQuery};
use anyhow::{Context, Result, ensure};
use mdt_algo::{Candidate, Entry, MORNING, Plan};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

#[derive(Serialize, Deserialize)]
pub struct Recipe {
    pub plan: String,
    pub previous: Option<String>,
    pub revision: String,
}

/// Read just the active plan and concurrency token, without opening a signing
/// identity or disclosing previous preferences to the model.
pub fn agent_morning(root: &Path) -> Result<serde_json::Value> {
    let db = Connection::open_with_flags(
        root.join("mdt.sqlite"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?;
    let current = recipe(&db)?;
    validate_plan(&current.plan)?;
    Ok(serde_json::json!({"plan":current.plan,"revision":current.revision}))
}

pub fn validate_plan(source: &str) -> Result<()> {
    Plan::parse(source, directory::valid_tag)?;
    Ok(())
}

fn recipe(db: &Connection) -> Result<Recipe> {
    let saved: Option<String> = db
        .query_row(
            "SELECT value FROM settings WHERE key='morning-v1'",
            [],
            |r| r.get(0),
        )
        .optional()?;
    Ok(match saved {
        Some(s) => serde_json::from_str(&s)?,
        None => Recipe {
            plan: MORNING.trim().into(),
            previous: None,
            revision: "default".into(),
        },
    })
}

#[derive(Serialize, Deserialize)]
struct Window {
    plan: String,
    watermark: i64,
    older: Option<FeedCursor>,
    ranked: Vec<Entry>,
}

#[derive(Serialize)]
pub struct Details {
    pub first: Vec<String>,
    pub entries: Vec<Entry>,
    pub generation: String,
    pub updated: i64,
}

#[derive(Serialize)]
pub struct Comparison {
    pub current: Vec<Entry>,
    pub proposed: Vec<Entry>,
    pub titles: HashMap<String, String>,
    pub evaluated: usize,
}

#[derive(Serialize)]
pub struct Status {
    pub generation: String,
    pub removed: Vec<String>,
    pub first: Vec<String>,
}

fn token() -> String {
    hex::encode(rand::random::<[u8; 16]>())
}

fn start() -> FeedCursor {
    FeedCursor {
        created_at: i64::MAX as u64,
        id: "~".into(),
    }
}

type CandidatePage = (Vec<Candidate>, Option<FeedCursor>, HashMap<String, String>);

// One query per window, and only when a plan needs this signal. Both ends
// must be public, current and visible. An unresolved or circle thread never
// establishes reciprocity. Ignore history added after this edition opened.
fn reciprocal_authors(db: &Connection, viewer: &str, watermark: i64) -> Result<HashSet<String>> {
    // Unary + removes TEXT affinity from the lookup key so SQLite can seek
    // the reply_parent expression index instead of scanning the entire history.
    let sql = format!(
        "WITH evidence AS NOT MATERIALIZED (
            SELECT p.id,p.author,json_extract(p.data,'$.metadata.reply_to') AS parent
            FROM posts p
            JOIN post_audiences a ON a.post_id=p.id
            JOIN post_audiences root ON root.post_id=a.root_id
            WHERE p.rowid<=?2 AND a.circle_id IS NULL AND root.circle_id IS NULL
              AND EXISTS(SELECT 1 FROM public_log l WHERE l.post_id=p.id)
              AND {}
        )
        SELECT other.author FROM evidence me JOIN evidence other ON other.id=me.parent
        WHERE me.author=?1 AND other.author<>?1
        INTERSECT
        SELECT other.author FROM evidence me JOIN evidence other ON other.parent=+me.id
        WHERE me.author=?1 AND other.author<>?1",
        crate::store::VISIBLE
    );
    let mut stmt = db.prepare_cached(&sql)?;
    let authors = stmt.query_map(params![viewer, watermark], |row| row.get(0))?;
    Ok(authors.collect::<rusqlite::Result<_>>()?)
}

fn candidates(
    db: &Connection,
    viewer: &str,
    before: FeedCursor,
    watermark: i64,
    limit: usize,
    reciprocal: bool,
) -> Result<CandidatePage> {
    let partners = if reciprocal {
        reciprocal_authors(db, viewer, watermark)?
    } else {
        HashSet::new()
    };
    let mut stmt = db.prepare_cached(&FeedQuery::Chronological.sql())?;
    let mut rows = stmt.query(params![
        before.created_at as i64,
        before.id,
        true,
        viewer,
        None::<String>,
        None::<String>,
        watermark
    ])?;
    let mut posts = Vec::new();
    let mut titles = HashMap::new();
    let mut last = None;
    while let Some(row) = rows.next()? {
        if posts.len() == limit {
            return Ok((posts, last, titles));
        }
        let doc: Document = serde_json::from_str(row.get_ref(0)?.as_str()?)?;
        last = Some(FeedCursor {
            created_at: doc.metadata.created_at,
            id: doc.id.clone(),
        });
        titles.insert(
            doc.id.clone(),
            format!(
                "{} · {}",
                doc.metadata.name,
                doc.body.chars().take(110).collect::<String>()
            ),
        );
        posts.push(Candidate {
            id: doc.id,
            reciprocal: partners.contains(&doc.metadata.author),
            author: doc.metadata.author,
            reply: doc.metadata.reply_to.is_some(),
            tags: directory::tags(&doc.body),
        });
    }
    Ok((posts, None, titles))
}

fn build(
    db: &Connection,
    viewer: &str,
    source: &str,
    before: FeedCursor,
    watermark: i64,
) -> Result<Window> {
    let plan = Plan::parse(source, directory::valid_tag)?;
    let (posts, older, _) = candidates(
        db,
        viewer,
        before,
        watermark,
        plan.window,
        plan.uses_reciprocal(),
    )?;
    Ok(Window {
        plan: source.into(),
        watermark,
        older,
        ranked: plan.rank(&posts),
    })
}

pub(crate) fn initialize(db: &Connection) -> Result<()> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS morning_head(
        singleton INTEGER PRIMARY KEY, generation TEXT, epoch TEXT, data TEXT, updated INTEGER);
        CREATE TEMP TABLE IF NOT EXISTS morning_windows(
        token TEXT PRIMARY KEY, generation TEXT, data TEXT, updated INTEGER, touched INTEGER, child TEXT);")?;
    // Invalidation participates in the same transaction as the change. Sync
    // batches coalesce into one rebuild; drafts and alert cursors cost nothing.
    for table in [
        "posts",
        "public_log",
        "follows",
        "blocked",
        "revision_edges",
        "revision_nodes",
        "post_audiences",
        "circles",
        "circle_people",
        "settings",
    ] {
        for op in ["INSERT", "DELETE", "UPDATE"] {
            let guard = if table == "settings" {
                if op == "DELETE" {
                    "WHEN old.key='morning-v1'"
                } else {
                    "WHEN new.key='morning-v1'"
                }
            } else {
                ""
            };
            db.execute_batch(&format!(
                "CREATE TEMP TRIGGER IF NOT EXISTS morning_{table}_{op}
                AFTER {op} ON {table} {guard} BEGIN DELETE FROM morning_head; END;"
            ))?;
        }
    }
    Ok(())
}

fn head(db: &Connection, viewer: &str) -> Result<(String, String, i64)> {
    let epoch: String = db.query_row(
        "SELECT value FROM settings WHERE key='sync_epoch'",
        [],
        |r| r.get(0),
    )?;
    if let Some(cached) = db
        .query_row(
            "SELECT generation,data,updated FROM morning_head WHERE singleton=1 AND epoch=?",
            [&epoch],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?
    {
        return Ok(cached);
    }
    let watermark = db.query_row("SELECT coalesce(max(rowid),0) FROM posts", [], |r| r.get(0))?;
    let window = build(db, viewer, &recipe(db)?.plan, start(), watermark)?;
    let data = serde_json::to_string(&window)?;
    let generation = token();
    let updated = now() as i64;
    db.execute(
        "INSERT OR REPLACE INTO morning_head VALUES(1,?1,?2,?3,?4)",
        params![generation, epoch, data, updated],
    )?;
    Ok((generation, data, updated))
}

// Use the same eligibility predicate for cached IDs as for the chronological
// feed. Seek by primary key so a stale session never rehydrates a hidden post.
fn eligible(
    root: &std::path::Path,
    db: &Connection,
    viewer: &str,
    ids: &[String],
) -> Result<HashMap<String, Document>> {
    let query = FeedQuery::Hydrate.sql();
    let mut stmt = db.prepare_cached(&query)?;
    let mut rows = stmt.query(params![
        serde_json::to_string(ids)?,
        0,
        true,
        viewer,
        None::<String>,
        None::<String>,
        i64::MAX
    ])?;
    let mut result = HashMap::new();
    while let Some(row) = rows.next()? {
        let doc: Document = serde_json::from_str(row.get_ref(0)?.as_str()?)?;
        result.insert(doc.id.clone(), crate::archive::hydrate(root, db, doc)?);
    }
    Ok(result)
}

impl Store {
    pub fn morning_recipe(&self) -> Result<Recipe> {
        let db = self.connection()?;
        recipe(&db)
    }

    pub fn apply_morning(&self, base: &str, source: &str) -> Result<Recipe> {
        validate_plan(source)?;
        self.write(|db| {
            let current = recipe(db)?;
            ensure!(
                current.revision == base,
                "Morning changed. Reopen the editor to compare again."
            );
            let next = Recipe {
                plan: source.into(),
                previous: Some(current.plan),
                revision: token(),
            };
            db.execute(
                "INSERT OR REPLACE INTO settings VALUES('morning-v1',?)",
                [serde_json::to_string(&next)?],
            )?;
            Ok(next)
        })
    }

    pub fn compare_morning(&self, base: &str, source: &str) -> Result<Comparison> {
        let proposed = Plan::parse(source, directory::valid_tag)?;
        let db = self.connection()?;
        let active = recipe(&db)?;
        ensure!(
            active.revision == base,
            "Morning changed. Reopen the editor to compare again."
        );
        let current = Plan::parse(&active.plan, directory::valid_tag)?;
        let (posts, _, titles) = candidates(
            &db,
            &self.identity().public_key(),
            start(),
            i64::MAX,
            current.window.max(proposed.window),
            current.uses_reciprocal() || proposed.uses_reciprocal(),
        )?;
        drop(db);
        Ok(Comparison {
            current: current.rank(&posts),
            proposed: proposed.rank(&posts),
            titles,
            evaluated: posts.len(),
        })
    }

    // Resolve only the first proposed group and recheck visibility before
    // returning documents. Never mutate the saved recipe or paging cursor.
    pub fn preview_morning(&self, base: &str, source: &str) -> Result<(Comparison, Vec<Document>)> {
        let comparison = self.compare_morning(base, source)?;
        let ids: Vec<_> = comparison
            .proposed
            .iter()
            .take_while(|entry| entry.group == 0)
            .map(|entry| entry.id.clone())
            .collect();
        let db = self.connection()?;
        let mut docs = eligible(self.root(), &db, &self.identity().public_key(), &ids)?;
        let posts = ids.iter().filter_map(|id| docs.remove(id)).collect();
        Ok((comparison, posts))
    }

    pub fn morning_status(&self, ids: &[String]) -> Result<Status> {
        ensure!(ids.len() <= 1000, "Too many posts to check");
        let db = self.connection()?;
        let viewer = self.identity().public_key();
        let (generation, data, _) = head(&db, &viewer)?;
        let window: Window = serde_json::from_str(&data)?;
        let mut query = db.prepare_cached(&FeedQuery::CheckIds.sql())?;
        let visible = query
            .query_map(
                params![
                    serde_json::to_string(ids)?,
                    0,
                    true,
                    viewer,
                    None::<String>,
                    None::<String>,
                    i64::MAX
                ],
                |row| row.get::<_, String>(0),
            )?
            .collect::<rusqlite::Result<std::collections::HashSet<_>>>()?;
        Ok(Status {
            generation,
            first: window
                .ranked
                .into_iter()
                .take_while(|e| e.group == 0)
                .map(|e| e.id)
                .collect(),
            removed: ids
                .iter()
                .filter(|id| !visible.contains(*id))
                .cloned()
                .collect(),
        })
    }

    pub fn morning_page(&self, cursor: Option<FeedCursor>) -> Result<(FeedPage, Details)> {
        let db = self.connection()?;
        let viewer = self.identity().public_key();
        let touched = now() as i64;
        let (mut key, mut offset, generation, mut data, updated) = if let Some(cursor) = cursor {
            let (generation,data,updated):(String,String,i64)=db.query_row("SELECT generation,data,updated FROM morning_windows WHERE token=? AND touched>=?",params![cursor.id,touched.saturating_sub(3600)],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional()?.context("Morning session expired. Refresh to continue.")?;
            (
                cursor.id,
                usize::try_from(cursor.created_at)?,
                generation,
                data,
                updated,
            )
        } else {
            let (generation, data, updated) = head(&db, &viewer)?;
            let key = token();
            db.execute(
                "INSERT INTO morning_windows VALUES(?,?,?,?,?,NULL)",
                params![key, generation, data, updated, touched],
            )?;
            (key, 0, generation, data, updated)
        };
        let mut window: Window = serde_json::from_str(&data)?;
        ensure!(offset <= window.ranked.len(), "Invalid Morning cursor");
        if offset == window.ranked.len()
            && let Some(before) = window.older.take()
        {
            let child: Option<String> = db.query_row(
                "SELECT child FROM morning_windows WHERE token=?",
                [&key],
                |r| r.get(0),
            )?;
            if let Some(child) = child {
                data = db
                    .query_row(
                        "SELECT data FROM morning_windows WHERE token=?",
                        [&child],
                        |r| r.get(0),
                    )
                    .optional()?
                    .context("Morning session expired. Refresh to continue.")?;
                window = serde_json::from_str(&data)?;
                key = child;
            } else {
                window = build(&db, &viewer, &window.plan, before, window.watermark)?;
                let child = token();
                db.execute(
                    "INSERT INTO morning_windows VALUES(?,?,?,?,?,NULL)",
                    params![
                        child,
                        generation,
                        serde_json::to_string(&window)?,
                        updated,
                        touched
                    ],
                )?;
                db.execute(
                    "UPDATE morning_windows SET child=? WHERE token=?",
                    params![child, key],
                )?;
                key = child;
            }
            offset = 0;
        }
        db.execute(
            "UPDATE morning_windows SET touched=? WHERE token=?",
            params![touched, key],
        )?;
        db.execute("DELETE FROM morning_windows WHERE token IN (SELECT token FROM morning_windows ORDER BY touched DESC,rowid DESC LIMIT -1 OFFSET 32) OR touched<?",[touched.saturating_sub(3600)])?;
        let mut entries = Vec::new();
        let mut posts = Vec::new();
        // Skip fully revoked groups, with bounded work per request.
        for _ in 0..5 {
            let Some(first) = window.ranked.get(offset) else {
                break;
            };
            let group: Vec<_> = window.ranked[offset..]
                .iter()
                .take_while(|e| e.group == first.group)
                .collect();
            offset += group.len();
            let ids: Vec<_> = group.iter().map(|e| e.id.clone()).collect();
            let mut visible = eligible(self.root(), &db, &viewer, &ids)?;
            for entry in group {
                if let Some(post) = visible.remove(&entry.id) {
                    entries.push(entry.clone());
                    posts.push(post);
                }
            }
            if !posts.is_empty() {
                break;
            }
        }
        let next = (offset < window.ranked.len() || window.older.is_some()).then_some(FeedCursor {
            id: key,
            created_at: offset as u64,
        });
        Ok((
            FeedPage { posts, next },
            Details {
                first: window
                    .ranked
                    .iter()
                    .take_while(|e| e.group == 0)
                    .map(|e| e.id.clone())
                    .collect(),
                entries,
                generation,
                updated,
            },
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    // An isolated, disposable projection exercises the actual eligibility and
    // ranking queries at scale without relaxing the real profile's quotas.
    #[test]
    #[ignore = "synthetic million-row SQLite benchmark"]
    fn synthetic_history() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::open(dir.path())?;
        let sample = store.publish("Practice #crs.land/o/music".into(), None)?;
        let viewer = store.identity().public_key();
        let db = Connection::open_in_memory()?;
        db.execute_batch(
            "CREATE TABLE posts(id TEXT PRIMARY KEY, author TEXT, created INTEGER, data TEXT);
        CREATE INDEX feed_order ON posts(created DESC,id DESC);
        CREATE TABLE follows(author TEXT PRIMARY KEY);
        CREATE TABLE blocked(author TEXT PRIMARY KEY);
        CREATE TABLE circles(owner TEXT,id TEXT,active INTEGER);
        CREATE TABLE circle_people(owner TEXT,id TEXT,author TEXT);
        CREATE TABLE post_audiences(post_id TEXT PRIMARY KEY,root_id TEXT,circle_id TEXT);
        CREATE TABLE revision_nodes(id TEXT PRIMARY KEY,status TEXT);
        CREATE TABLE revision_edges(parent TEXT PRIMARY KEY,child TEXT);
        CREATE TABLE withdrawn_posts(post_id TEXT PRIMARY KEY);
        CREATE TABLE settings(key TEXT PRIMARY KEY,value TEXT);
        INSERT INTO settings VALUES('sync_epoch','bench');",
        )?;
        let mut previous = 0;
        for count in [1000, 10000, 100000, 1000000] {
            db.execute("WITH RECURSIVE series(i) AS (SELECT ?1 UNION ALL SELECT i+1 FROM series WHERE i<?2)
                INSERT INTO posts SELECT printf('%064x',i),?3,i,json_set(?4,'$.id',printf('%064x',i),'$.metadata.created_at',i) FROM series",
                params![previous+1,count,viewer,serde_json::to_string(&sample)?])?;
            db.execute(
                "INSERT INTO post_audiences SELECT id,id,NULL FROM posts WHERE created>?",
                [previous],
            )?;
            db.execute(
                "INSERT INTO revision_nodes SELECT id,'verified' FROM posts WHERE created>?",
                [previous],
            )?;
            previous = count;
            let mut times = Vec::new();
            for _ in 0..20 {
                let started = Instant::now();
                let ranked = build(&db, &viewer, MORNING, start(), i64::MAX)?;
                times.push(started.elapsed());
                assert_eq!(ranked.ranked.len(), 1000);
            }
            times.sort();
            println!(
                "{count} rows, newest 1000 query + rank, debug={}, p50={:?} p95={:?}",
                cfg!(debug_assertions),
                times[9],
                times[18]
            );
        }
        Ok(())
    }
}
