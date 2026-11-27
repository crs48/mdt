//! Local, resumable social graph. Only public provider identities are stored here.
use anyhow::{Context, Result, ensure};
use mdt_core::file_index::{Collection, FileIndex};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Person {
    pub id: String,
    pub handle: String,
    pub name: String,
    pub legacy_alias: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Job {
    pub platform: String,
    pub account: String,
    pub direction: String,
    pub generation: i64,
    pub cursor: Option<String>,
    pub status: String,
    pub count: usize,
    pub detail: String,
}
#[derive(Serialize)]
pub struct ConnectionEntry {
    pub person: Person,
    pub following: bool,
    pub follower: bool,
}
#[derive(Serialize)]
pub struct Page {
    pub connections: Vec<ConnectionEntry>,
    pub next: Option<String>,
}
pub struct Graph(FileIndex);
const COLLECTIONS: &[Collection] = &[
    Collection {
        name: "jobs",
        columns: &["platform", "account", "direction", "data"],
        keys: 3,
        json: &["data"],
    },
    Collection {
        name: "edges",
        columns: &[
            "platform",
            "account",
            "direction",
            "id",
            "handle",
            "name",
            "alias",
            "generation",
        ],
        keys: 4,
        json: &[],
    },
];
impl Graph {
    pub fn open(root: &Path) -> Result<Self> {
        let db = FileIndex::open(root,"social_graph","social-graph.sqlite","
          CREATE TABLE IF NOT EXISTS jobs(platform TEXT,account TEXT,direction TEXT,data TEXT,PRIMARY KEY(platform,account,direction));
          CREATE TABLE IF NOT EXISTS edges(platform TEXT,account TEXT,direction TEXT,id TEXT,handle TEXT,name TEXT,alias TEXT,generation INTEGER,PRIMARY KEY(platform,account,direction,id));
          CREATE INDEX IF NOT EXISTS graph_lookup ON edges(platform,id);",COLLECTIONS)?;
        Ok(Self(db))
    }
    pub fn rebuild(&self) -> Result<()> {
        self.0.rebuild()
    }
    pub fn jobs(&self) -> Result<Vec<Job>> {
        let mut stmt = self
            .0
            .read()?
            .prepare("SELECT data FROM jobs ORDER BY platform,direction")?;
        stmt.query_map([], |r| r.get::<_, String>(0))?
            .map(|row| Ok(serde_json::from_str(&row?)?))
            .collect()
    }
    pub fn start(
        &self,
        platform: &str,
        account: &str,
        direction: &str,
        restart: bool,
    ) -> Result<Job> {
        ensure!(
            matches!(platform, "x" | "bluesky") && matches!(direction, "following" | "followers"),
            "Invalid graph scope"
        );
        let prior: Option<String> = self
            .0
            .read()?
            .query_row(
                "SELECT data FROM jobs WHERE platform=? AND account=? AND direction=?",
                params![platform, account, direction],
                |r| r.get(0),
            )
            .optional()?;
        let prior = prior
            .map(|raw| serde_json::from_str::<Job>(&raw))
            .transpose()?;
        let job = if !restart && let Some(prior) = prior.as_ref() {
            prior.clone()
        } else {
            Job {
                platform: platform.into(),
                account: account.into(),
                direction: direction.into(),
                generation: prior.map(|j| j.generation + 1).unwrap_or(1),
                cursor: None,
                status: "importing".into(),
                count: 0,
                detail: String::new(),
            }
        };
        self.save(&job)?;
        Ok(job)
    }
    pub fn save(&self, job: &Job) -> Result<()> {
        self.0.write(|db| Self::save_in(db, job))
    }
    fn save_in(db: &Connection, job: &Job) -> Result<()> {
        db.execute("INSERT INTO jobs VALUES(?,?,?,?) ON CONFLICT(platform,account,direction) DO UPDATE SET data=excluded.data WHERE data<>excluded.data",params![job.platform,job.account,job.direction,serde_json::to_string(job)?])?;
        Ok(())
    }
    pub fn apply(&mut self, job: &mut Job, people: &[Person], next: Option<String>) -> Result<()> {
        ensure!(people.len() <= 1000, "Graph page exceeds limit");
        ensure!(
            next.as_ref()
                .is_none_or(|s| s.len() <= 2048 && !s.is_empty()),
            "Invalid graph cursor"
        );
        ensure!(
            next.is_none() || next != job.cursor,
            "Provider repeated its graph cursor"
        );
        let updated = self.0.write(|tx| {
        for person in people {
            tx.execute("INSERT INTO edges VALUES(?,?,?,?,?,?,?,?) ON CONFLICT(platform,account,direction,id) DO UPDATE SET handle=excluded.handle,name=excluded.name,alias=excluded.alias,generation=excluded.generation",params![job.platform,job.account,job.direction,person.id,person.handle,person.name,person.legacy_alias,job.generation])?;
        }
        let total: i64 = tx.query_row("SELECT count(*) FROM edges", [], |r| r.get(0))?;
        ensure!(
            total <= 200_000,
            "Local social graph limit reached (200,000 relationships)"
        );
        let count:i64=tx.query_row("SELECT count(*) FROM edges WHERE platform=? AND account=? AND direction=? AND generation=?",params![job.platform,job.account,job.direction,job.generation],|r|r.get(0))?;
        let mut updated = job.clone();
        updated.count = count as usize;
        updated.cursor = next;
        updated.status = if updated.cursor.is_some() {
            "importing"
        } else {
            "complete"
        }
        .into();
        updated.detail = String::new();
        if updated.status == "complete" {
            // A partial refresh never deletes relationships from the previous complete scan.
            tx.execute("DELETE FROM edges WHERE platform=? AND account=? AND direction=? AND generation<>?",params![job.platform,job.account,job.direction,job.generation])?;
        }
        Self::save_in(tx, &updated)?;
        Ok(updated)
        })?;
        *job = updated;
        Ok(())
    }
    pub fn page(
        &self,
        platform: &str,
        account: &str,
        cursor: Option<&str>,
        limit: usize,
    ) -> Result<Page> {
        let limit = limit.clamp(1, 100);
        ensure!(
            cursor.is_none_or(|s| s.len() <= 2048),
            "Invalid connection cursor"
        );
        let mut stmt=self.0.read()?.prepare("SELECT id,handle,name,alias,max(direction='following'),max(direction='followers') FROM edges WHERE platform=? AND account=? AND id>? GROUP BY id ORDER BY id LIMIT ?")?;
        let mut connections = stmt
            .query_map(
                params![platform, account, cursor.unwrap_or(""), (limit + 1) as i64],
                |r| {
                    Ok(ConnectionEntry {
                        person: Person {
                            id: r.get(0)?,
                            handle: r.get(1)?,
                            name: r.get(2)?,
                            legacy_alias: r.get(3)?,
                        },
                        following: r.get(4)?,
                        follower: r.get(5)?,
                    })
                },
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let more = connections.len() > limit;
        connections.truncate(limit);
        let next = if more {
            connections.last().map(|c| c.person.id.clone())
        } else {
            None
        };
        Ok(Page { connections, next })
    }
}

pub fn parse_page(
    platform: &str,
    direction: &str,
    response: &Value,
) -> Result<(Vec<Person>, Option<String>)> {
    ensure!(
        response
            .get("errors")
            .is_none_or(|v| v.as_array().is_some_and(Vec::is_empty)),
        "Provider returned an incomplete relationship page"
    );
    let field = if platform == "x" {
        "data"
    } else if direction == "following" {
        "follows"
    } else {
        "followers"
    };
    let people = if let Some(array) = response[field].as_array() {
        array.as_slice()
    } else {
        ensure!(
            platform == "x"
                && response
                    .pointer("/meta/result_count")
                    .and_then(Value::as_u64)
                    == Some(0),
            "Provider omitted its relationship list"
        );
        &[]
    };
    ensure!(people.len() <= 1000, "Provider graph page exceeds limit");
    let people = people
        .iter()
        .map(|v| {
            let id = v[if platform == "x" { "id" } else { "did" }]
                .as_str()
                .context("Missing account ID")?;
            let handle = v[if platform == "x" {
                "username"
            } else {
                "handle"
            }]
            .as_str()
            .context("Missing public handle")?;
            let alias = if platform == "x" {
                ensure!(
                    !id.is_empty() && id.len() <= 20 && id.bytes().all(|b| b.is_ascii_digit()),
                    "Invalid X account ID"
                );
                Some(crate::aliases::x_hash(handle)?)
            } else {
                ensure!(crate::identity::valid_did(id), "Invalid Bluesky DID");
                ensure!(handle.len() <= 253, "Invalid Bluesky handle");
                None
            };
            let name = v[if platform == "x" {
                "name"
            } else {
                "displayName"
            }]
            .as_str()
            .unwrap_or(handle)
            .chars()
            .take(80)
            .collect();
            Ok(Person {
                id: id.into(),
                handle: handle.into(),
                name,
                legacy_alias: alias,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let cursor = response.pointer(if platform == "x" {
        "/meta/next_token"
    } else {
        "/cursor"
    });
    let next = match cursor {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) if !s.is_empty() && s.len() <= 2048 => Some(s.clone()),
        _ => anyhow::bail!("Invalid provider graph cursor"),
    };
    Ok((people, next))
}
