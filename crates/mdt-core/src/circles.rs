//! Advisory audiences for public posts. Rosters and subscriptions stay in the local journal.
use crate::{Document, Identity, Store, document::valid_id};
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

pub const PREFIX: &str = "<!-- mdt.audience ";
const SUFFIX: &str = " -->";
const MAX_DIRECTIVE: usize = 2048;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Audience {
    pub id: String,
    pub label: String,
}

fn valid_circle_id(id: &str) -> bool {
    id.len() == 16
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn validate_label(label: &str) -> Result<()> {
    ensure!(
        !label.trim().is_empty() && label.len() <= 80 && !label.chars().any(char::is_control),
        "Choose a circle name of 1–80 UTF-8 bytes without control characters"
    );
    Ok(())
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
        (valid_circle_id(&hint.id) && validate_label(&hint.label).is_ok()).then_some(hint)
    }

    pub fn attach(&self, body: &str) -> Result<String> {
        ensure!(
            !body.starts_with(PREFIX),
            "The post already has an audience directive"
        );
        // Keep even a label containing HTML delimiters inside one Markdown comment.
        let fields = serde_json::to_string(self)?
            .replace('<', "\\u003c")
            .replace('>', "\\u003e");
        Ok(format!("{PREFIX}{fields}{SUFFIX}\n\n{body}"))
    }
}

#[derive(Serialize)]
pub struct Circle {
    pub owner: String,
    pub id: String,
    pub label: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Membership {
    owner: String,
    id: String,
    label: String,
    recipient: String,
    sequence: i64,
    active: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Invitation {
    membership: Membership,
    signature: String,
}

impl Membership {
    fn signed_bytes(&self) -> Result<Vec<u8>> {
        let mut bytes = b"MDT circle membership\0".to_vec();
        bytes.extend(serde_jcs::to_vec(self)?);
        Ok(bytes)
    }
}

pub(crate) fn initialize(db: &Connection) -> Result<()> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS circles(owner TEXT NOT NULL,id TEXT NOT NULL,label TEXT NOT NULL,sequence INTEGER NOT NULL,active INTEGER NOT NULL,PRIMARY KEY(owner,id));
        CREATE TABLE IF NOT EXISTS circle_members(id TEXT NOT NULL,recipient TEXT NOT NULL,sequence INTEGER NOT NULL,active INTEGER NOT NULL,PRIMARY KEY(id,recipient));")?;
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

    pub fn circles(&self) -> Result<Vec<Circle>> {
        let db = self.connection()?;
        Ok(db
            .prepare("SELECT owner,id,label FROM circles WHERE active=1 ORDER BY label,owner,id")?
            .query_map([], |r| {
                Ok(Circle {
                    owner: r.get(0)?,
                    id: r.get(1)?,
                    label: r.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn save_circle(&self, id: Option<&str>, label: &str) -> Result<Circle> {
        let label = label.trim();
        validate_label(label)?;
        let owner = self.identity().public_key();
        let key = id
            .map(str::to_owned)
            .unwrap_or_else(|| URL_SAFE_NO_PAD.encode(rand::random::<[u8; 12]>()));
        self.write(|db| {
            if id.is_some() {
                ensure!(
                    db.execute(
                        "UPDATE circles SET label=? WHERE owner=? AND id=?",
                        params![label, owner, key]
                    )? == 1,
                    "Unknown circle"
                );
            } else {
                db.execute(
                    "INSERT INTO circles VALUES(?,?,?,0,1)",
                    params![owner, key, label],
                )?;
            }
            Ok(())
        })?;
        Ok(Circle {
            owner,
            id: key,
            label: label.to_owned(),
        })
    }

    pub fn owned_audience(&self, id: &str) -> Result<Audience> {
        let label = self
            .connection()?
            .query_row(
                "SELECT label FROM circles WHERE owner=? AND id=? AND active=1",
                params![self.identity().public_key(), id],
                |r| r.get(0),
            )
            .optional()?
            .context("Unknown circle")?;
        Ok(Audience {
            id: id.into(),
            label,
        })
    }

    pub fn circle_members(&self, id: &str) -> Result<Vec<String>> {
        let db = self.connection()?;
        Ok(db
            .prepare(
                "SELECT recipient FROM circle_members WHERE id=? AND active=1 ORDER BY recipient",
            )?
            .query_map([id], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn circle_invitation(&self, id: &str, recipient: &str, active: bool) -> Result<String> {
        let owner = self.identity().public_key();
        ensure!(
            valid_id(recipient) && recipient != owner,
            "Choose another MDT author key"
        );
        let membership = self.write(|db| {
            let label = db.query_row("SELECT label FROM circles WHERE owner=? AND id=?", params![owner,id], |r| r.get(0)).optional()?.context("Unknown circle")?;
            let sequence = db.query_row("INSERT INTO circle_members VALUES(?1,?2,1,?3)
                ON CONFLICT(id,recipient) DO UPDATE SET sequence=sequence+1,active=excluded.active RETURNING sequence",
                params![id,recipient,active], |r| r.get(0))?;
            Ok(Membership {owner,id:id.into(),label,recipient:recipient.into(),active,sequence})
        })?;
        let signature = self.identity().sign(&membership.signed_bytes()?);
        Ok(serde_json::to_string(&Invitation {
            membership,
            signature,
        })?)
    }

    pub fn accept_circle(&self, ticket: &str) -> Result<()> {
        ensure!(ticket.len() <= 2048, "Circle invitation too large");
        let Invitation {
            membership: m,
            signature,
        } = serde_json::from_str(ticket)?;
        ensure!(
            m.recipient == self.identity().public_key()
                && valid_id(&m.owner)
                && m.owner != m.recipient
                && valid_circle_id(&m.id)
                && m.sequence > 0,
            "Invalid circle invitation for this profile"
        );
        validate_label(&m.label)?;
        Identity::verify(&m.owner, &m.signed_bytes()?, &signature)?;
        self.write(|db| {
            db.execute("INSERT INTO circles VALUES(?1,?2,?3,?4,?5) ON CONFLICT(owner,id) DO UPDATE SET label=excluded.label,sequence=excluded.sequence,active=excluded.active WHERE excluded.sequence>circles.sequence",
                params![m.owner,m.id,m.label,m.sequence,m.active])?;
            Ok(())
        })
    }

    pub fn unsubscribe_circle(&self, owner: &str, id: &str) -> Result<()> {
        ensure!(
            owner != self.identity().public_key(),
            "This is your own circle"
        );
        self.write(|db| {
            db.execute(
                "UPDATE circles SET active=0 WHERE owner=? AND id=?",
                params![owner, id],
            )?;
            Ok(())
        })
    }
}
