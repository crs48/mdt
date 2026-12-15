//! Advisory audiences for public posts. Rosters and subscriptions stay in the local journal.
use crate::{Document, Store};
use anyhow::{Result, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

pub const PREFIX: &str = "<!-- mdt.audience ";
const SUFFIX: &str = " -->";
const MAX_DIRECTIVE: usize = 2048;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Audience {
    pub id: String,
}

fn valid_circle_id(id: &str) -> bool {
    id.len() == 16
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

impl Audience {
    pub fn read(body: &str) -> Option<Self> {
        let rest = body.strip_prefix(PREFIX)?;
        let end = rest
            .bytes()
            .take(MAX_DIRECTIVE + 1)
            .position(|c| c == b'\n')
            .unwrap_or(rest.len());
        if end > MAX_DIRECTIVE {
            return None;
        }
        let raw = rest[..end].trim_end_matches('\r').strip_suffix(SUFFIX)?;
        let hint: Self = serde_json::from_str(raw).ok()?;
        valid_circle_id(&hint.id).then_some(hint)
    }

    pub fn attach(&self, body: &str) -> Result<String> {
        ensure!(
            !body.starts_with(PREFIX),
            "The post already has an audience directive"
        );
        ensure!(valid_circle_id(&self.id), "Invalid circle ID");
        let fields = serde_json::to_string(self)?;
        Ok(format!("{PREFIX}{fields}{SUFFIX}\n\n{body}"))
    }
}

mod roster;
pub use roster::{Circle, DeviceLink, Member, PendingPost};
pub(crate) fn initialize(db: &Connection) -> Result<()> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS circles(owner TEXT NOT NULL,id TEXT NOT NULL,label TEXT NOT NULL,sequence INTEGER NOT NULL,active INTEGER NOT NULL,PRIMARY KEY(owner,id));
        CREATE TABLE IF NOT EXISTS circle_members(id TEXT NOT NULL,recipient TEXT NOT NULL,sequence INTEGER NOT NULL,active INTEGER NOT NULL,PRIMARY KEY(id,recipient));")?;
    roster::schema(db)?;
    let tx = db.unchecked_transaction()?;
    tx.execute_batch("CREATE TABLE IF NOT EXISTS post_audiences(post_id TEXT PRIMARY KEY, parent_id TEXT, root_id TEXT, circle_id TEXT);
        CREATE INDEX IF NOT EXISTS pending_audiences ON post_audiences(parent_id) WHERE root_id IS NULL")?;
    {
        // Also catch up on posts received by an older reader sharing this profile.
        let mut missing = tx.prepare(
            "SELECT data FROM posts p WHERE NOT EXISTS
            (SELECT 1 FROM post_audiences a WHERE a.post_id=p.id) ORDER BY created,id",
        )?;
        for row in missing.query_map([], |r| r.get::<_, String>(0))? {
            index(&tx, &serde_json::from_str(&row?)?)?;
        }
    }
    tx.commit()?;
    Ok(())
}

pub(crate) fn index(db: &Connection, post: &Document) -> Result<()> {
    let parent = post
        .metadata
        .revision
        .as_ref()
        .map(|r| &r.root)
        .or(post.metadata.reply_to.as_ref());
    let circle = post
        .body
        .starts_with(PREFIX)
        .then(|| Audience::read(&post.body).map_or_else(String::new, |hint| hint.id));
    // A missing ancestor can arrive later from a different peer. Only signed
    // parent links determine which author's circle owns a reply or revision.
    let root: Option<String> = if let Some(parent) = parent {
        db.query_row(
            "SELECT root_id FROM post_audiences WHERE post_id=?",
            [parent],
            |r| r.get(0),
        )
        .optional()?
        .flatten()
    } else {
        Some(post.id.clone())
    };
    db.execute(
        "INSERT INTO post_audiences VALUES(?,?,?,?)",
        params![post.id, parent, root, circle],
    )?;
    if let Some(root) = root {
        db.execute("WITH RECURSIVE waiting(id) AS (
            SELECT post_id FROM post_audiences WHERE parent_id=?1 AND root_id IS NULL
            UNION SELECT a.post_id FROM post_audiences a JOIN waiting w ON a.parent_id=w.id WHERE a.root_id IS NULL
        ) UPDATE post_audiences SET root_id=?2 WHERE post_id IN (SELECT id FROM waiting)",params![post.id,root])?;
    }
    Ok(())
}

impl Store {
    pub fn post_audience(&self, id: &str) -> Result<Option<Audience>> {
        let raw: Option<String> = self
            .connection()?
            .query_row(
                "SELECT p.data FROM post_audiences a
            JOIN post_audiences root ON root.post_id=a.root_id AND root.circle_id IS NOT NULL
            JOIN posts p ON p.id=root.post_id WHERE a.post_id=?",
                [id],
                |r| r.get(0),
            )
            .optional()?;
        raw.map(|s| Ok(Audience::read(&serde_json::from_str::<Document>(&s)?.body)))
            .transpose()
            .map(Option::flatten)
    }
}
