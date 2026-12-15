use crate::{
    limits::{self, RootUsage},
    protocol::{AccountQuery, Announcement, Binding, Match},
};
use anyhow::{Context, Result, ensure};
use mdt_core::circle_mail::{Envelope, MailItem, PAGE, ReadInbox, inbox};
use mdt_core::document::valid_id;
use rusqlite::{Connection, OptionalExtension, params};
use std::{
    path::Path,
    sync::{Mutex, MutexGuard},
};

pub struct Registry {
    connection: Mutex<Connection>,
    limits: crate::limits::Limits,
}

// Signed claims belong to posts. Before transfer, only the largest live size
// is a bound. Once bytes are available, require a live claim of that exact size
// and prefer the MIME detected independently from the verified bytes.
pub(crate) const MEDIA_BOUND: &str = "
    SELECT manifest FROM public_attachments a
    WHERE hash=$1 AND NOT EXISTS(SELECT 1 FROM withdrawn_posts w WHERE w.post_id=a.post_id)
    ORDER BY bytes DESC,post_id LIMIT 1";
#[cfg(feature = "server")]
pub(crate) const MEDIA_EXACT: &str = "
    SELECT manifest FROM public_attachments a
    WHERE hash=$1 AND bytes=$2 AND NOT EXISTS(SELECT 1 FROM withdrawn_posts w WHERE w.post_id=a.post_id)
    ORDER BY (mime=$3) DESC,post_id LIMIT 1";
impl Registry {
    pub async fn verify_bluesky(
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
        Ok(binding)
    }
    pub fn open(path: &Path) -> Result<Self> {
        Self::open_with_limits(path, crate::limits::Limits::default())
    }
    pub fn open_with_limits(path: &Path, limits: crate::limits::Limits) -> Result<Self> {
        limits.validate()?;
        let db = Connection::open(path)?;
        db.busy_timeout(std::time::Duration::from_secs(5))?;
        db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;
            CREATE TABLE IF NOT EXISTS circle_mail(cursor INTEGER PRIMARY KEY AUTOINCREMENT, inbox TEXT NOT NULL, slot TEXT NOT NULL, revision INTEGER NOT NULL, data TEXT NOT NULL, UNIQUE(inbox,slot));
            CREATE INDEX IF NOT EXISTS mail_page ON circle_mail(inbox,cursor);
            CREATE TABLE IF NOT EXISTS presence(author TEXT PRIMARY KEY,issued INTEGER NOT NULL,expires INTEGER NOT NULL,data TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS providers(post_id TEXT NOT NULL,author TEXT NOT NULL,PRIMARY KEY(post_id,author));
            CREATE INDEX IF NOT EXISTS providers_author ON providers(author);
            CREATE TABLE IF NOT EXISTS bindings(platform TEXT NOT NULL,account TEXT NOT NULL,author TEXT NOT NULL,alias TEXT,expires INTEGER NOT NULL,data TEXT NOT NULL,PRIMARY KEY(platform,account,author));
            CREATE INDEX IF NOT EXISTS binding_alias ON bindings(alias,expires);
            CREATE TABLE IF NOT EXISTS documents(id TEXT PRIMARY KEY,author TEXT NOT NULL,created INTEGER NOT NULL,data TEXT NOT NULL,bytes INTEGER NOT NULL);
            CREATE VIEW IF NOT EXISTS posts AS SELECT id,data FROM documents;
            CREATE INDEX IF NOT EXISTS documents_created ON documents(created DESC,id DESC);
            CREATE INDEX IF NOT EXISTS documents_author_created ON documents(author,created DESC,id DESC);
            CREATE VIRTUAL TABLE IF NOT EXISTS search USING fts5(id UNINDEXED,body,tokenize='unicode61');")?;
        // Core indexes typed documents through "posts". Shadow the deployed
        // view on this connection only, so an archived root stays unavailable
        // to a hybrid revision, even when rebuilding from unordered receipts.
        db.execute_batch(
            "CREATE TEMP VIEW posts AS SELECT id,data FROM main.documents
            WHERE json_extract(data,'$.metadata.format') IN ('mdt.post.v4','mdt.withdrawal.v3');",
        )?;
        mdt_core::revisions::initialize(&db)?;
        // Classic withdrawal state is authoritative for old links and media.
        // The hybrid archive cannot rebuild a missing classic projection.
        let incomplete: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM documents WHERE id NOT IN (SELECT id FROM revision_nodes))",
            [],
            |row| row.get(0),
        )?;
        ensure!(
            !incomplete,
            "Incomplete classic revision index. Restore the original tracker database."
        );
        db.execute_batch("DELETE FROM search WHERE id IN (SELECT post_id FROM withdrawn_posts) OR id IN (SELECT id FROM revision_nodes WHERE status='withdrawal');
            INSERT INTO search(id,body) SELECT d.id,json_extract(d.data,'$.body') FROM documents d JOIN revision_nodes n ON n.id=d.id
                WHERE n.status<>'withdrawal' AND d.id NOT IN (SELECT id FROM search) AND NOT EXISTS(SELECT 1 FROM withdrawn_posts w WHERE w.post_id=d.id);")?;
        let media_indexed: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='public_attachments')", [], |r| r.get(0))?;
        if !media_indexed {
            db.execute_batch("BEGIN;
                CREATE TABLE public_attachments(post_id TEXT NOT NULL,hash TEXT NOT NULL,bytes INTEGER NOT NULL,mime TEXT NOT NULL,manifest TEXT NOT NULL,PRIMARY KEY(post_id,hash));
                CREATE INDEX attachment_sizes ON public_attachments(hash,bytes DESC,post_id);
                INSERT INTO public_attachments SELECT d.id,json_extract(a.value,'$.hash'),json_extract(a.value,'$.size'),json_extract(a.value,'$.mime'),a.value FROM documents d,json_each(d.data,'$.metadata.attachments') a;
                COMMIT;")?;
        }
        // Migration scans existing rows once. Triggers keep admission checks constant-time.
        let initialized: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='registry_usage')", [], |r| r.get(0))?;
        db.execute_batch("BEGIN;
            CREATE INDEX IF NOT EXISTS presence_expiry ON presence(expires,author);
            CREATE INDEX IF NOT EXISTS binding_expiry ON bindings(expires);
            CREATE TABLE IF NOT EXISTS registry_usage(singleton INTEGER PRIMARY KEY CHECK(singleton=1),peers INTEGER NOT NULL,providers INTEGER NOT NULL,bindings INTEGER NOT NULL,documents INTEGER NOT NULL,bytes INTEGER NOT NULL,last_gc INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS provider_usage(author TEXT PRIMARY KEY,entries INTEGER NOT NULL);
            CREATE TRIGGER IF NOT EXISTS usage_presence_insert AFTER INSERT ON presence BEGIN UPDATE registry_usage SET peers=peers+1; END;
            CREATE TRIGGER IF NOT EXISTS usage_presence_delete AFTER DELETE ON presence BEGIN UPDATE registry_usage SET peers=peers-1; END;
            CREATE TRIGGER IF NOT EXISTS usage_provider_insert AFTER INSERT ON providers BEGIN
                UPDATE registry_usage SET providers=providers+1;
                INSERT INTO provider_usage VALUES(new.author,1) ON CONFLICT(author) DO UPDATE SET entries=entries+1;
            END;
            CREATE TRIGGER IF NOT EXISTS usage_provider_delete AFTER DELETE ON providers BEGIN
                UPDATE registry_usage SET providers=providers-1;
                UPDATE provider_usage SET entries=entries-1 WHERE author=old.author;
                DELETE FROM provider_usage WHERE author=old.author AND entries=0;
            END;
            CREATE TRIGGER IF NOT EXISTS usage_binding_insert AFTER INSERT ON bindings BEGIN UPDATE registry_usage SET bindings=bindings+1; END;
            CREATE TRIGGER IF NOT EXISTS usage_binding_delete AFTER DELETE ON bindings BEGIN UPDATE registry_usage SET bindings=bindings-1; END;
            CREATE TRIGGER IF NOT EXISTS usage_document_insert AFTER INSERT ON documents BEGIN UPDATE registry_usage SET documents=documents+1,bytes=bytes+new.bytes; END;
            CREATE TRIGGER IF NOT EXISTS usage_document_delete AFTER DELETE ON documents BEGIN UPDATE registry_usage SET documents=documents-1,bytes=bytes-old.bytes; END;
            CREATE TRIGGER IF NOT EXISTS usage_document_update AFTER UPDATE OF bytes ON documents BEGIN UPDATE registry_usage SET bytes=bytes+new.bytes-old.bytes; END;")?;
        if !initialized {
            db.execute_batch("INSERT INTO registry_usage SELECT 1,(SELECT count(*) FROM presence),(SELECT count(*) FROM providers),(SELECT count(*) FROM bindings),(SELECT count(*) FROM documents),(SELECT coalesce(sum(bytes),0) FROM documents),0;
                INSERT INTO provider_usage SELECT author,count(*) FROM providers GROUP BY author;")?;
        }
        db.execute_batch(include_str!("admission.sql"))?;
        db.execute_batch("COMMIT;")?;
        Ok(Self {
            connection: Mutex::new(db),
            limits,
        })
    }

    pub fn put_mail(&self, m: &Envelope) -> Result<()> {
        crate::circle_mail::verify_envelope(m)?;
        let data = serde_json::to_string(m)?;
        let mut db = self.db()?;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let previous: Option<i64> = tx
            .query_row(
                "SELECT revision FROM circle_mail WHERE inbox=? AND slot=?",
                params![m.inbox, m.slot],
                |r| r.get(0),
            )
            .optional()?;
        if previous.is_some_and(|rev| rev >= m.revision) {
            return Ok(());
        }
        if previous.is_none() {
            let count: i64 = tx.query_row(
                "SELECT count(*) FROM (SELECT 1 FROM circle_mail WHERE inbox=? LIMIT 512)",
                [&m.inbox],
                |r| r.get(0),
            )?;
            let total: i64 = tx.query_row("SELECT count(*) FROM circle_mail", [], |r| r.get(0))?;
            // Reserve the maximum envelope size for each occupied slot.
            let capacity = (self.limits.document_bytes / 34000).min(self.limits.documents);
            ensure!(
                count < 512 && total < capacity,
                "Encrypted mailbox capacity reached"
            );
        }
        tx.execute(
            "DELETE FROM circle_mail WHERE inbox=? AND slot=?",
            params![m.inbox, m.slot],
        )?;
        tx.execute(
            "INSERT INTO circle_mail(inbox,slot,revision,data) VALUES(?,?,?,?)",
            params![m.inbox, m.slot, m.revision, data],
        )?;
        tx.commit()?;
        Ok(())
    }
    pub fn read_mail(&self, r: &ReadInbox) -> Result<Vec<MailItem>> {
        crate::circle_mail::verify_read(r, mdt_core::now())?;
        let address = inbox(&r.author);
        let rows: Vec<(i64, String)> = self.db()?
            .prepare("SELECT cursor,data FROM circle_mail WHERE inbox=? AND cursor>? ORDER BY cursor LIMIT ?")?
            .query_map(params![address, r.after, PAGE as i64], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        rows.into_iter()
            .map(|(cursor, data)| {
                Ok(MailItem {
                    cursor,
                    envelope: serde_json::from_str(&data)?,
                })
            })
            .collect()
    }
    pub fn ready(&self) -> Result<()> {
        self.db()?.query_row("SELECT 1", [], |_| Ok(()))?;
        Ok(())
    }
    pub fn document_count(&self) -> Result<i64> {
        // Startup checks the hybrid projection against its own archive.
        // Admission quotas still account for both generations of documents.
        Ok(self
            .db()?
            .query_row("SELECT count(*) FROM posts", [], |r| r.get(0))?)
    }
    fn db(&self) -> Result<MutexGuard<'_, Connection>> {
        self.connection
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
        // Expired records are excluded at read time. Reclamation is indexed, bounded,
        // and amortized so one announcement cannot trigger a whole-directory sweep.
        let last_gc: i64 = tx.query_row("SELECT last_gc FROM registry_usage", [], |r| r.get(0))?;
        if now.saturating_sub(last_gc as u64) >= 60 {
            let cutoff = now.saturating_sub(86400) as i64;
            tx.execute("DELETE FROM providers WHERE rowid IN (SELECT r.rowid FROM presence p JOIN providers r ON r.author=p.author WHERE p.expires<? LIMIT 2048)", [cutoff])?;
            tx.execute("DELETE FROM presence WHERE author IN (SELECT p.author FROM presence p WHERE p.expires<? AND NOT EXISTS(SELECT 1 FROM providers r WHERE r.author=p.author) LIMIT 128)", [cutoff])?;
            tx.execute("UPDATE registry_usage SET last_gc=?", [now as i64])?;
        }
        tx.execute("INSERT INTO presence VALUES(?,?,?,?) ON CONFLICT(author) DO UPDATE SET issued=excluded.issued,expires=excluded.expires,data=excluded.data",
            params![presence.author,presence.issued_at as i64,presence.expires_at as i64,serde_json::to_string(announcement)?])?;
        for id in &presence.posts {
            tx.execute(
                "INSERT OR IGNORE INTO providers VALUES(?,?)",
                params![id, presence.author],
            )?;
        }
        let (peers, inventories): (i64, i64) =
            tx.query_row("SELECT peers,providers FROM registry_usage", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?;
        let own: i64 = tx
            .query_row(
                "SELECT entries FROM provider_usage WHERE author=?",
                [&presence.author],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or(0);
        ensure!(peers <= self.limits.peers, "Tracker peer capacity reached");
        ensure!(
            inventories <= self.limits.providers && own <= self.limits.providers_per_peer,
            "Tracker inventory capacity reached"
        );
        tx.commit()?;
        Ok(())
    }
    /// Only call after a provider OAuth result or authoritative PDS proof was verified.
    #[cfg(feature = "server")]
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
            "DELETE FROM bindings WHERE rowid IN (SELECT rowid FROM bindings WHERE expires<=? LIMIT 512)",
            [mdt_core::now() as i64],
        )?;
        let total: i64 = db.query_row("SELECT bindings FROM registry_usage", [], |r| r.get(0))?;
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
        ensure!(
            exists || total < self.limits.bindings,
            "Tracker account capacity reached"
        );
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
        if mdt_core::withdrawals::contains(&db, id)? {
            return Ok(vec![]);
        }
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
        self.project_document(post, false, || Ok(()))
    }

    fn root_usage(db: &Connection, post: &mdt_core::Document) -> Result<RootUsage> {
        Ok(db.query_row(
            limits::ROOT_USAGE,
            params![post.metadata.author, post.root_id()],
            |row| {
                Ok(RootUsage {
                    present: row.get(0)?,
                    largest_notice: row.get(1)?,
                })
            },
        )?)
    }

    #[cfg(feature = "server")]
    pub(crate) fn pending_publications(&self) -> Result<bool> {
        Ok(self.db()?.query_row(
            "SELECT EXISTS(SELECT 1 FROM pending_publications)",
            [],
            |r| r.get(0),
        )?)
    }

    #[cfg(feature = "server")]
    pub(crate) fn initialize_media(&self, archived: i64) -> Result<()> {
        self.db()?.execute(limits::INITIALIZE_MEDIA, [archived])?;
        Ok(())
    }

    #[cfg(feature = "server")]
    pub(crate) fn media_usage(&self) -> Result<i64> {
        Ok(self
            .db()?
            .query_row(limits::MEDIA_USAGE, [], |row| row.get(0))?)
    }

    #[cfg(feature = "server")]
    pub(crate) fn reserve_media(&self, hash: &str, bytes: i64) -> Result<()> {
        let mut db = self.db()?;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        if tx.execute(limits::RESERVE_MEDIA, [hash])? == 1 {
            ensure!(
                tx.execute(limits::CHARGE_MEDIA, [bytes, self.limits.s3_media_bytes])? == 1,
                "S3 media capacity reached"
            );
        }
        tx.commit()?;
        Ok(())
    }

    #[cfg(feature = "server")]
    pub(crate) fn finish_replay(&self, archived: Option<i64>) -> Result<()> {
        let mut db = self.db()?;
        let tx = db.transaction()?;
        let (records, bytes) = tx.query_row(limits::RESTORED_USAGE, [], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?;
        self.limits.check_usage(records, bytes)?;
        tx.execute("DELETE FROM pending_publications", [])?;
        if let Some(bytes) = archived {
            tx.execute("DELETE FROM s3_media_reservations", [])?;
            tx.execute("DELETE FROM s3_media_usage", [])?;
            tx.execute(limits::INITIALIZE_MEDIA, [bytes])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub(crate) fn project_document(
        &self,
        post: &mdt_core::Document,
        restoring: bool,
        archive: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        post.verify()?;
        let raw = serde_json::to_string(post)?;
        let bytes = raw.len() as i64;
        let mut db = self.db()?;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM documents WHERE id=?)",
            [&post.id],
            |r| r.get(0),
        )?;
        if exists {
            return Ok(());
        }
        let root = Self::root_usage(&tx, post)?;
        let pending: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM pending_publications WHERE id=?)",
            [&post.id],
            |r| r.get(0),
        )?;
        let tx = if !restoring && !pending {
            let usage = tx.query_row(
                limits::ADMISSION_USAGE,
                params![post.metadata.author, post.root_id()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )?;
            let charge = self
                .limits
                .charge(usage, &root, post.is_withdrawal(), bytes)?;
            tx.execute(
                "INSERT INTO pending_publications VALUES(?,?,?,?)",
                params![post.id, post.metadata.author, post.root_id(), charge],
            )?;
            tx.commit()?;
            db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?
        } else {
            tx
        };
        tx.execute(
            "INSERT INTO documents VALUES(?,?,?,?,?)",
            params![
                post.id,
                post.metadata.author,
                post.metadata.created_at as i64,
                raw,
                bytes
            ],
        )?;
        mdt_core::revisions::index(&tx, post)?;
        if post.is_withdrawal() {
            tx.execute("DELETE FROM search WHERE id IN (SELECT post_id FROM withdrawn_posts WHERE withdrawal_id=?)", [&post.id])?;
        } else if !mdt_core::withdrawals::contains(&tx, &post.id)? {
            tx.execute(
                "INSERT INTO search(id,body) VALUES(?,?)",
                params![post.id, post.body],
            )?;
        }
        for attachment in &post.metadata.attachments {
            tx.execute(
                "INSERT INTO public_attachments VALUES(?,?,?,?,?)",
                params![
                    post.id,
                    attachment.hash,
                    attachment.size as i64,
                    attachment.mime,
                    serde_json::to_string(attachment)?
                ],
            )?;
        }
        let (records, credit) = root.credit(post.is_withdrawal(), bytes);
        if credit > 0 {
            tx.execute(limits::CREDIT, params![records, credit])?;
        }
        tx.execute("DELETE FROM pending_publications WHERE id=?", [&post.id])?;
        archive()?;
        tx.commit()?;
        Ok(())
    }
    /// An upgraded public viewer may still request an existing classic link.
    /// Keep these bytes out of typed v4 documents, feeds, and witness proofs.
    #[cfg(feature = "server")]
    pub(crate) fn public_value(&self, id: &str) -> Result<serde_json::Value> {
        let value: serde_json::Value = serde_json::from_str(&self.public_json(id, true)?)?;
        ensure!(value["id"] == id, "Cached ID mismatch");
        ensure!(
            matches!(
                value["metadata"]["format"].as_str(),
                Some(
                    "mdt.post.v1"
                        | "mdt.post.v2"
                        | "mdt.post.v3"
                        | "mdt.withdrawal.v1"
                        | "mdt.withdrawal.v2"
                        | "mdt.post.v4"
                        | "mdt.withdrawal.v3"
                )
            ),
            "Unsupported cached post"
        );
        Ok(value)
    }
    pub fn document(&self, id: &str) -> Result<mdt_core::Document> {
        Ok(serde_json::from_str(&self.public_json(id, false)?)?)
    }
    fn public_json(&self, id: &str, allow_classic: bool) -> Result<String> {
        ensure!(valid_id(id), "Invalid post ID");
        let raw: String = self
            .db()?
            .query_row("SELECT data FROM documents d WHERE id=?1 AND (?2 OR EXISTS(SELECT 1 FROM posts p WHERE p.id=d.id)) AND NOT EXISTS(SELECT 1 FROM withdrawn_posts w WHERE w.post_id=d.id)", params![id,allow_classic], |r| r.get(0))
            .optional()?
            .context("Post not found")?;
        Ok(raw)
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
            "SELECT d.data FROM documents d WHERE (d.created,d.id)<(?1,?2) AND (?3 IS NULL OR d.author=?3) AND {predicate}
            AND json_extract(d.data,'$.metadata.format')='mdt.post.v4'
            AND EXISTS(SELECT 1 FROM revision_nodes n WHERE n.id=d.id AND n.status='verified')
            AND NOT EXISTS(SELECT 1 FROM withdrawn_posts w WHERE w.post_id=d.id)
            AND NOT EXISTS(SELECT 1 FROM revision_edges e JOIN revision_nodes n ON n.id=e.child WHERE e.parent=d.id AND n.status='verified')
            ORDER BY d.created DESC,d.id DESC LIMIT ?5"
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
            .query_row(MEDIA_BOUND, [hash], |r| r.get(0))
            .optional()?
            .context("Public attachment not found")?;
        Ok(serde_json::from_str(&raw)?)
    }

    #[cfg(feature = "server")]
    pub(crate) fn media_exact(
        &self,
        hash: &str,
        size: u64,
        mime: &str,
    ) -> Result<mdt_core::Attachment> {
        let raw: String = self
            .db()?
            .query_row(MEDIA_EXACT, params![hash, size as i64, mime], |r| r.get(0))
            .optional()?
            .context("Public attachment not found")?;
        Ok(serde_json::from_str(&raw)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mdt_core::Identity;
    fn fixture(identity: &Identity, now: u64, posts: Vec<String>) -> Announcement {
        let info = mdt_net::PeerInfo {
            // A hybrid author ID is a digest, independent of the transport key.
            address: iroh::EndpointAddr::new(iroh::SecretKey::from_bytes(&[17; 32]).public()),
            author: identity.public_key(),
            name: "Fixture".into(),
            epoch: "0".repeat(32),
        };
        Announcement::create(
            identity,
            mdt_net::encode_ticket(identity, info).unwrap(),
            posts,
            now,
        )
        .unwrap()
    }
    fn assert_counts(registry: &Registry) {
        let db = registry.db().unwrap();
        let observed: (i64, i64, i64, i64, i64) = db
            .query_row(
                "SELECT peers,providers,bindings,documents,bytes FROM registry_usage",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .unwrap();
        let actual = db.query_row("SELECT (SELECT count(*) FROM presence),(SELECT count(*) FROM providers),(SELECT count(*) FROM bindings),(SELECT count(*) FROM documents),(SELECT coalesce(sum(bytes),0) FROM documents)", [], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?))).unwrap();
        assert_eq!(observed, actual);
    }
    #[test]
    fn duplicate_refresh_at_capacity_is_allowed_and_overflow_rolls_back() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("tracker.sqlite");
        let registry = Registry::open(&path).unwrap();
        let identity = Identity::generate();
        let now = mdt_core::now();
        let original = fixture(&identity, now, vec![format!("{:064x}", 1)]);
        registry.announce(&original, now).unwrap();
        registry.db().unwrap().execute("WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM n WHERE x<100000) INSERT OR IGNORE INTO providers SELECT printf('%064x',x),? FROM n", [identity.public_key()]).unwrap();
        registry.announce(&original, now).unwrap();
        let overflow = fixture(&identity, now + 1, vec!["f".repeat(64)]);
        assert!(
            registry
                .announce(&overflow, now + 1)
                .unwrap_err()
                .to_string()
                .contains("capacity")
        );
        assert!(registry.providers(&"f".repeat(64), now).unwrap().is_empty());
        assert_eq!(
            registry
                .presence(&identity.public_key(), now)
                .unwrap()
                .unwrap()
                .presence
                .issued_at,
            now
        );
        assert_counts(&registry);
        drop(registry);
        assert_counts(&Registry::open(&path).unwrap());
    }
    #[test]
    fn expiry_and_legacy_migration_keep_counts_consistent() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("tracker.sqlite");
        let registry = Registry::open(&path).unwrap();
        let old = Identity::generate();
        let now = mdt_core::now();
        registry
            .announce(&fixture(&old, now, vec!["a".repeat(64)]), now)
            .unwrap();
        assert!(
            registry
                .providers(&"a".repeat(64), now + 901)
                .unwrap()
                .is_empty()
        );
        let later = now + 86400 + 901;
        registry
            .announce(
                &fixture(&Identity::generate(), later, vec!["b".repeat(64)]),
                later,
            )
            .unwrap();
        assert_counts(&registry);
        assert_eq!(
            registry
                .db()
                .unwrap()
                .query_row("SELECT peers FROM registry_usage", [], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            1
        );
        // Legacy DB has no counters. Keep contents, rebuild accounting once on open.
        registry
            .db()
            .unwrap()
            .execute_batch("DROP TABLE registry_usage; DROP TABLE provider_usage;")
            .unwrap();
        drop(registry);
        assert_counts(&Registry::open(&path).unwrap());
    }
}
