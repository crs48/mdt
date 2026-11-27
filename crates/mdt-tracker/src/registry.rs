use crate::protocol::{AccountQuery, Announcement, Binding, Match};
use anyhow::{Context, Result, ensure};
use mdt_core::document::valid_id;
use rusqlite::{Connection, OptionalExtension, params};
use std::{
    path::Path,
    sync::{Mutex, MutexGuard},
};

pub struct Registry(Mutex<Connection>);
impl Registry {
    pub async fn verify_bluesky(
        &self,
        http: &mdt_social::http::SafeHttp,
        did: &str,
        author: &str,
    ) -> Result<Binding> {
        let (proof, handle) = mdt_social::proof::verify_pds(http, did, author).await?;
        let now = mdt_core::now();
        let binding = Binding {
            platform: "bluesky".into(),
            account: did.into(),
            handle,
            author: author.into(),
            verified_at: now,
            expires_at: proof.claim.expires_at.min(now + 86400),
            alias: None,
            proof: Some(proof),
        };
        self.bind_verified(&binding)?;
        Ok(binding)
    }
    pub fn open(path: &Path) -> Result<Self> {
        let db = Connection::open(path)?;
        db.busy_timeout(std::time::Duration::from_secs(5))?;
        db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;
            CREATE TABLE IF NOT EXISTS presence(author TEXT PRIMARY KEY,issued INTEGER NOT NULL,expires INTEGER NOT NULL,data TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS providers(post_id TEXT NOT NULL,author TEXT NOT NULL,PRIMARY KEY(post_id,author));
            CREATE INDEX IF NOT EXISTS providers_author ON providers(author);
            CREATE TABLE IF NOT EXISTS bindings(platform TEXT NOT NULL,account TEXT NOT NULL,author TEXT NOT NULL,alias TEXT,expires INTEGER NOT NULL,data TEXT NOT NULL,PRIMARY KEY(platform,account,author));
            CREATE INDEX IF NOT EXISTS binding_alias ON bindings(alias,expires);
            CREATE TABLE IF NOT EXISTS documents(id TEXT PRIMARY KEY,author TEXT NOT NULL,created INTEGER NOT NULL,data TEXT NOT NULL,bytes INTEGER NOT NULL);
            CREATE INDEX IF NOT EXISTS documents_created ON documents(created DESC,id DESC);
            CREATE TABLE IF NOT EXISTS media(hash TEXT PRIMARY KEY,manifest TEXT NOT NULL);
            CREATE INDEX IF NOT EXISTS documents_author_created ON documents(author,created DESC,id DESC);
            CREATE VIRTUAL TABLE IF NOT EXISTS search USING fts5(id UNINDEXED,body,tokenize='unicode61');
            INSERT INTO search(id,body) SELECT id,json_extract(data,'$.body') FROM documents WHERE id NOT IN (SELECT id FROM search);")?;
        Ok(Self(Mutex::new(db)))
    }
    fn db(&self) -> Result<MutexGuard<'_, Connection>> {
        self.0
            .lock()
            .map_err(|_| anyhow::anyhow!("Tracker database lock poisoned"))
    }
    pub fn announce(&self, announcement: &Announcement, now: u64) -> Result<()> {
        announcement.verify(now)?;
        let presence = &announcement.presence;
        let mut db = self.db()?;
        let tx = db.transaction()?;
        let previous: Option<i64> = tx
            .query_row(
                "SELECT issued FROM presence WHERE author=?",
                [&presence.author],
                |r| r.get(0),
            )
            .optional()?;
        ensure!(
            previous.is_none_or(|issued| issued <= presence.issued_at as i64),
            "Stale presence replay"
        );
        // Reclaim old inventories; presence keeps the current inventory alive across small announcements.
        tx.execute(
            "DELETE FROM providers WHERE author IN (SELECT author FROM presence WHERE expires<?)",
            [now.saturating_sub(86400) as i64],
        )?;
        tx.execute(
            "DELETE FROM presence WHERE expires<?",
            [now.saturating_sub(86400) as i64],
        )?;
        let peers: i64 = tx.query_row("SELECT count(*) FROM presence", [], |r| r.get(0))?;
        ensure!(
            previous.is_some() || peers < 10000,
            "Tracker peer capacity reached"
        );
        let inventories: i64 = tx.query_row("SELECT count(*) FROM providers", [], |r| r.get(0))?;
        let own: i64 = tx.query_row(
            "SELECT count(*) FROM providers WHERE author=?",
            [&presence.author],
            |r| r.get(0),
        )?;
        ensure!(
            inventories + presence.posts.len() as i64 <= 1_000_000
                && own + presence.posts.len() as i64 <= 100_000,
            "Tracker inventory capacity reached"
        );
        tx.execute("INSERT INTO presence VALUES(?,?,?,?) ON CONFLICT(author) DO UPDATE SET issued=excluded.issued,expires=excluded.expires,data=excluded.data",
            params![presence.author,presence.issued_at as i64,presence.expires_at as i64,serde_json::to_string(announcement)?])?;
        for id in &presence.posts {
            tx.execute(
                "INSERT OR IGNORE INTO providers VALUES(?,?)",
                params![id, presence.author],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
    /// Only call after a provider OAuth result or authoritative PDS proof was verified.
    pub(crate) fn bind_verified(&self, binding: &Binding) -> Result<()> {
        AccountQuery {
            platform: binding.platform.clone(),
            account: binding.account.clone(),
        }
        .validate()?;
        ensure!(
            valid_id(&binding.author) && binding.handle.len() <= 253,
            "Invalid verified binding"
        );
        let db = self.db()?;
        db.execute(
            "DELETE FROM bindings WHERE expires<=?",
            [mdt_core::now() as i64],
        )?;
        let total: i64 = db.query_row("SELECT count(*) FROM bindings", [], |r| r.get(0))?;
        ensure!(total < 160_000, "Tracker account capacity reached");
        let count: i64 = db.query_row(
            "SELECT count(*) FROM bindings WHERE platform=? AND account=?",
            params![binding.platform, binding.account],
            |r| r.get(0),
        )?;
        let exists: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM bindings WHERE platform=? AND account=? AND author=?)",
            params![binding.platform, binding.account, binding.author],
            |r| r.get(0),
        )?;
        ensure!(exists || count < 16, "Account device limit reached");
        db.execute("INSERT INTO bindings VALUES(?,?,?,?,?,?) ON CONFLICT(platform,account,author) DO UPDATE SET alias=excluded.alias,expires=excluded.expires,data=excluded.data",
            params![binding.platform,binding.account,binding.author,binding.alias,binding.expires_at as i64,serde_json::to_string(binding)?])?;
        Ok(())
    }
    pub fn presence(&self, author: &str, now: u64) -> Result<Option<Announcement>> {
        ensure!(valid_id(author), "Invalid author");
        self.db()?
            .query_row(
                "SELECT data FROM presence WHERE author=? AND expires>?",
                params![author, now as i64],
                |r| r.get::<_, String>(0),
            )
            .optional()?
            .map(|raw| Ok(serde_json::from_str(&raw)?))
            .transpose()
    }
    pub fn providers(&self, id: &str, now: u64) -> Result<Vec<Announcement>> {
        ensure!(valid_id(id), "Invalid post ID");
        let db = self.db()?;
        let rows=db.prepare("SELECT p.data FROM providers r JOIN presence p ON p.author=r.author WHERE r.post_id=? AND p.expires>? ORDER BY p.issued DESC LIMIT 20")?
            .query_map(params![id,now as i64],|r|r.get::<_,String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
        rows.into_iter()
            .map(|raw| Ok(serde_json::from_str(&raw)?))
            .collect()
    }
    pub fn lookup(&self, accounts: &[AccountQuery], now: u64) -> Result<Vec<Match>> {
        ensure!(
            !accounts.is_empty() && accounts.len() <= 100,
            "Look up between 1 and 100 public accounts"
        );
        let db = self.db()?;
        let mut bindings = std::collections::BTreeMap::new();
        for account in accounts {
            account.validate()?;
            let sql = if account.platform == "x_alias" {
                "SELECT data FROM bindings WHERE platform='x' AND alias=?2 AND expires>?3 LIMIT 16"
            } else {
                "SELECT data FROM bindings WHERE platform=?1 AND account=?2 AND expires>?3 LIMIT 16"
            };
            let rows = db
                .prepare(sql)?
                .query_map(
                    params![account.platform, account.account, now as i64],
                    |r| r.get::<_, String>(0),
                )?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            for raw in rows {
                let binding: Binding = serde_json::from_str(&raw)?;
                bindings.insert(
                    (
                        binding.platform.clone(),
                        binding.account.clone(),
                        binding.author.clone(),
                    ),
                    binding,
                );
            }
        }
        drop(db);
        bindings
            .into_values()
            .map(|binding| {
                Ok(Match {
                    presence: self.presence(&binding.author, now)?,
                    binding,
                })
            })
            .collect()
    }
    pub fn cache_document(&self, post: &mdt_core::Document) -> Result<()> {
        post.verify()?;
        let raw = serde_json::to_string(post)?;
        let mut db = self.db()?;
        let tx = db.transaction()?;
        let exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM documents WHERE id=?)",
            [&post.id],
            |r| r.get(0),
        )?;
        if exists {
            return Ok(());
        }
        let (count, bytes): (i64, i64) = tx.query_row(
            "SELECT count(*),coalesce(sum(bytes),0) FROM documents",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        ensure!(
            count < 100_000 && bytes + raw.len() as i64 <= 512 * 1024 * 1024,
            "Public document cache capacity reached"
        );
        tx.execute(
            "INSERT INTO documents VALUES(?,?,?,?,?)",
            params![
                post.id,
                post.metadata.author,
                post.metadata.created_at as i64,
                raw,
                raw.len() as i64
            ],
        )?;
        tx.execute(
            "INSERT INTO search(id,body) VALUES(?,?)",
            params![post.id, post.body],
        )?;
        for attachment in &post.metadata.attachments {
            tx.execute(
                "INSERT OR IGNORE INTO media VALUES(?,?)",
                params![attachment.hash, serde_json::to_string(attachment)?],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
    pub fn document(&self, id: &str) -> Result<mdt_core::Document> {
        ensure!(valid_id(id), "Invalid post ID");
        let raw: String = self
            .db()?
            .query_row("SELECT data FROM documents WHERE id=?", [id], |r| r.get(0))
            .optional()?
            .context("Post not found")?;
        Ok(serde_json::from_str(&raw)?)
    }
    pub fn search(&self, query: mdt_core::catalog::Query) -> Result<crate::protocol::SearchPage> {
        ensure!(query.text.len() <= 512, "Search is limited to 512 bytes");
        ensure!(
            query.author.as_ref().is_none_or(|id| valid_id(id)),
            "Invalid author"
        );
        let cursor = query.cursor.unwrap_or(mdt_core::FeedCursor {
            created_at: 9_007_199_254_740_991,
            id: "~".into(),
        });
        let limit = query.limit.unwrap_or(20).clamp(1, 50);
        let db = self.db()?;
        // Quoted phrases keep user input out of the FTS query language.
        let text = query.text.trim();
        let phrase = format!("\"{}\"", text.replace('"', "\"\""));
        let predicate = if text.is_empty() {
            "1=1"
        } else {
            "d.id IN (SELECT id FROM search WHERE search MATCH ?4)"
        };
        let sql = format!(
            "SELECT d.data FROM documents d WHERE (d.created,d.id)<(?1,?2) AND (?3 IS NULL OR d.author=?3) AND {predicate} ORDER BY d.created DESC,d.id DESC LIMIT ?5"
        );
        let rows = db
            .prepare(&sql)?
            .query_map(
                params![
                    cursor.created_at.min(i64::MAX as u64) as i64,
                    cursor.id,
                    query.author,
                    phrase,
                    (limit + 1) as i64
                ],
                |r| r.get::<_, String>(0),
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let available = rows.len();
        let mut posts = Vec::new();
        let mut bytes = 0;
        for raw in rows {
            if posts.len() == limit || bytes + raw.len() > 512 * 1024 {
                break;
            }
            bytes += raw.len();
            posts.push(serde_json::from_str::<mdt_core::Document>(&raw)?);
        }
        let next = if posts.len() < available {
            posts.last().map(|p| mdt_core::FeedCursor {
                created_at: p.metadata.created_at,
                id: p.id.clone(),
            })
        } else {
            None
        };
        Ok(crate::protocol::SearchPage { posts, next })
    }
    pub fn media(&self, hash: &str) -> Result<mdt_core::Attachment> {
        ensure!(valid_id(hash), "Invalid media hash");
        let raw: String = self
            .db()?
            .query_row("SELECT manifest FROM media WHERE hash=?", [hash], |r| {
                r.get(0)
            })
            .optional()?
            .context("Public attachment not found")?;
        Ok(serde_json::from_str(&raw)?)
    }
}
