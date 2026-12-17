use crate::{
    Document, Identity, Source,
    document::valid_id,
    identity::{ProfileKeys, SigningKeyStore, private_directory},
    now,
};
use anyhow::{Context, Result, ensure};
use fs2::FileExt;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
};

const MAX_STORED_BYTES: i64 = 512 * 1024 * 1024;
const MAX_POSTS: i64 = 100_000;

pub(crate) const VISIBLE: &str = "NOT EXISTS(SELECT 1 FROM blocked b WHERE b.author=p.author)
            AND NOT EXISTS(SELECT 1 FROM withdrawn_posts w WHERE w.post_id=p.id)
            AND EXISTS(SELECT 1 FROM revision_nodes n WHERE n.id=p.id AND n.status='verified')
            AND NOT EXISTS(SELECT 1 FROM revision_edges e JOIN revision_nodes n ON n.id=e.child WHERE e.parent=p.id AND n.status='verified')";

pub(crate) enum FeedQuery {
    Chronological,
    Hydrate,
    CheckIds,
}

impl FeedQuery {
    pub(crate) fn sql(self) -> String {
        let columns = if matches!(self, Self::CheckIds) {
            "p.id"
        } else {
            "p.data"
        };
        let scope = match self {
            Self::Chronological => "(p.created,p.id)<(?1,?2)",
            Self::Hydrate | Self::CheckIds => "p.id IN (SELECT value FROM json_each(?1))",
        };
        format!("SELECT {columns} FROM posts p
            JOIN revision_nodes head ON head.id=p.id
            JOIN post_audiences a ON a.post_id=p.id
            LEFT JOIN post_audiences anchor ON anchor.post_id=a.root_id
            LEFT JOIN posts origin ON origin.id=a.root_id
            WHERE {scope}
            AND p.rowid <= ?7
            AND (?5 IS NOT NULL OR p.author=?4 OR (a.root_id IS NOT NULL
                AND (a.circle_id IS NULL OR a.circle_id=anchor.circle_id)
                AND (anchor.circle_id IS NULL OR (
                    NOT EXISTS(SELECT 1 FROM blocked b WHERE b.author=origin.author)
                    AND EXISTS(SELECT 1 FROM circles c JOIN circle_people member ON member.owner=c.owner AND member.id=c.id WHERE member.author=origin.author AND c.id=anchor.circle_id AND c.active=1 AND NOT EXISTS(SELECT 1 FROM blocked b WHERE b.author=c.owner))))))
            AND NOT EXISTS(SELECT 1 FROM blocked b WHERE b.author=p.author)
            AND (?3=0 OR p.author IN (SELECT author FROM follows) OR p.author=?4)
            AND (?5 IS NULL OR p.author=?5)
            AND NOT EXISTS(SELECT 1 FROM withdrawn_posts w WHERE w.post_id=p.id)
            AND head.status='verified'
            AND NOT EXISTS(SELECT 1 FROM revision_edges e JOIN revision_nodes n ON n.id=e.child WHERE e.parent=p.id AND n.status='verified')
            AND (?6 IS NULL OR instr(json_extract(p.data,'$.body'),'#'||?6)>0)
            ORDER BY p.created DESC,p.id DESC")
    }
}

pub struct Store {
    db: Mutex<Connection>,
    identity: Identity,
    keys: ProfileKeys,
    root: PathBuf,
    blobs: crate::BlobStore,
    pub(crate) interest_lock: Mutex<()>,
    pub(crate) community: Mutex<Option<crate::community::Profile>>,
    _lock: File,
    recovery_required: AtomicBool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeedCursor {
    pub created_at: u64,
    pub id: String,
}

#[derive(Serialize)]
pub struct FeedPage {
    pub posts: Vec<Document>,
    pub next: Option<FeedCursor>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Contact {
    pub author: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Delivery {
    pub post_id: String,
    pub destination: String,
    pub status: String,
    pub detail: Option<String>,
}

/// A page can always carry one maximum-size document. Keep room for framing
/// and proof-group metadata separately from the sum of document sizes.
pub const MAX_SYNC_FRAME: usize = 600 * 1024;
pub const MAX_SYNC_POSTS: usize = 32;
pub const MAX_SYNC_MEDIA: usize = 100;
const _: () = assert!(crate::document::MAX_FILE < MAX_SYNC_FRAME);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncPage {
    pub posts: Vec<Document>,
    pub next: u64,
    pub more: bool,
}

impl Store {
    /// File-backed signing keys for disposable fixtures and the network lab.
    /// Refuses profiles that use OS credentials. Apps should use open_with_keychain.
    pub fn open(root: &Path) -> Result<Self> {
        Self::open_inner(root, None)
    }

    pub fn open_with_keychain(root: &Path, keychain: Arc<dyn SigningKeyStore>) -> Result<Self> {
        Self::open_inner(root, Some(keychain))
    }

    fn open_inner(root: &Path, keychain: Option<Arc<dyn SigningKeyStore>>) -> Result<Self> {
        private_directory(root)?;
        let lock = File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(root.join("profile.lock"))?;
        lock.try_lock_exclusive()
            .context("This MDT profile is already open")?;
        crate::journal::check_profile_format(root)?;
        let (keys, identity) = ProfileKeys::open(root, keychain)?;
        let mut needs_rebuild = !root.join("mdt.sqlite").exists()
            && (root.join(".mdt/state/journal/ready.json").exists()
                || root.join("library").exists());
        let open_index = || -> Result<Connection> {
            let db = Connection::open(root.join("mdt.sqlite"))?;
            db.busy_timeout(std::time::Duration::from_secs(5))?;
            Self::schema(&db)?;
            Ok(db)
        };
        let db = match open_index() {
            Ok(db) => db,
            Err(error) if root.join(".mdt/state/journal/ready.json").exists()
                && error.chain().any(|cause| matches!(cause.downcast_ref::<rusqlite::Error>(), Some(rusqlite::Error::SqliteFailure(code, _)) if matches!(code.code, rusqlite::ErrorCode::DatabaseCorrupt | rusqlite::ErrorCode::NotADatabase))) => {
                let quarantine = crate::library::create_directories(root, &Path::new(".mdt/quarantine").join(format!("index-{}",hex::encode(rand::random::<[u8;8]>()))))?;
                for name in ["mdt.sqlite", "mdt.sqlite-wal", "mdt.sqlite-shm"] {
                    let source = root.join(name);
                    if source.exists() { std::fs::rename(&source, quarantine.join(name))?; }
                }
                crate::library::sync_directory(root)?;
                crate::library::sync_directory(&quarantine)?;
                needs_rebuild = true;
                open_index()?
            },
            Err(error) => return Err(error),
        };
        let blobs = crate::BlobStore::open(root)?;
        let mut db = db;
        crate::journal::initialize(root, &mut db)?;
        // Disposable profile-local projection. Read-only clients can identify our
        // replies without opening signing files. Never copy this from a journal.
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS profile_author(
            singleton INTEGER PRIMARY KEY CHECK(singleton=1), author TEXT NOT NULL)",
        )?;
        db.execute(
            "INSERT INTO profile_author VALUES(1,?1) ON CONFLICT(singleton)
             DO UPDATE SET author=excluded.author WHERE author<>excluded.author",
            [identity.public_key()],
        )?;
        let store = Self {
            db: Mutex::new(db),
            identity,
            keys,
            root: root.into(),
            blobs,
            interest_lock: Mutex::new(()),
            community: Mutex::new(None),
            _lock: lock,
            recovery_required: AtomicBool::new(false),
        };
        if needs_rebuild {
            store.rebuild_index()?;
        }
        store.upgrade_circle_rosters()?;
        store.write(crate::outbox::recover)?;
        // Maintenance is optional. A damaged old file must not prevent startup.
        let _ = store.compact_batch(false);
        Ok(store)
    }

    pub(crate) fn schema(db: &Connection) -> Result<()> {
        db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA foreign_keys=ON;
            CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY,value TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS posts(id TEXT PRIMARY KEY,author TEXT NOT NULL,created INTEGER NOT NULL,data TEXT NOT NULL,bytes INTEGER NOT NULL);
            CREATE INDEX IF NOT EXISTS reply_parent ON posts(json_extract(data,'$.metadata.reply_to'));
            CREATE INDEX IF NOT EXISTS repost_link ON posts(substr(json_extract(data,'$.body'),1,85));
            CREATE INDEX IF NOT EXISTS quote_link ON posts(substr(json_extract(data,'$.body'),1,84));
            CREATE INDEX IF NOT EXISTS feed_order ON posts(created DESC,id DESC);
            CREATE INDEX IF NOT EXISTS author_feed ON posts(author,created DESC,id DESC);
            CREATE TABLE IF NOT EXISTS post_files(post_id TEXT PRIMARY KEY,path TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS alert_preferences(id INTEGER PRIMARY KEY,data TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS alert_cursor(id INTEGER PRIMARY KEY,seq INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS alert_reactions(author TEXT,post_id TEXT,kind TEXT,PRIMARY KEY(author,post_id,kind));
            CREATE TABLE IF NOT EXISTS public_log(seq INTEGER PRIMARY KEY AUTOINCREMENT,post_id TEXT NOT NULL UNIQUE);
            CREATE TABLE IF NOT EXISTS public_media(hash TEXT PRIMARY KEY,size INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS follows(author TEXT PRIMARY KEY,name TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS blocked(author TEXT PRIMARY KEY);
            CREATE TABLE IF NOT EXISTS outbox(post_id TEXT NOT NULL,destination TEXT NOT NULL,status TEXT NOT NULL,detail TEXT,PRIMARY KEY(post_id,destination));
            CREATE TABLE IF NOT EXISTS imports(platform TEXT NOT NULL,account TEXT NOT NULL,source_id TEXT NOT NULL,post_id TEXT NOT NULL,PRIMARY KEY(platform,account,source_id));
            CREATE TABLE IF NOT EXISTS publish_requests(key TEXT PRIMARY KEY,fingerprint TEXT NOT NULL,post_id TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS peer_cursors(peer TEXT PRIMARY KEY,cursor INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS attachments(post_id TEXT NOT NULL,hash TEXT NOT NULL,manifest TEXT NOT NULL,PRIMARY KEY(post_id,hash));
            CREATE INDEX IF NOT EXISTS attachment_hash ON attachments(hash);
            CREATE TABLE IF NOT EXISTS usage(singleton INTEGER PRIMARY KEY CHECK(singleton=1),posts INTEGER NOT NULL,bytes INTEGER NOT NULL);
            INSERT OR IGNORE INTO usage VALUES(1,0,0);
            CREATE TRIGGER IF NOT EXISTS count_post AFTER INSERT ON posts BEGIN UPDATE usage SET posts=posts+1,bytes=bytes+new.bytes WHERE singleton=1; END;
            PRAGMA user_version=1;")?;
        // Disposable routing index: seek directly to one author's next public event.
        // Build once for existing profiles; journal replay maintains it through triggers.
        let has_author_log: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='public_author_log')", [], |r| r.get(0))?;
        db.execute_batch("BEGIN;
            CREATE TABLE IF NOT EXISTS public_author_log(author TEXT NOT NULL,seq INTEGER NOT NULL,post_id TEXT NOT NULL,PRIMARY KEY(author,seq));
            CREATE TRIGGER IF NOT EXISTS author_log_insert AFTER INSERT ON public_log BEGIN
                INSERT INTO public_author_log SELECT author,new.seq,new.post_id FROM posts WHERE id=new.post_id;
            END;
            CREATE TRIGGER IF NOT EXISTS author_log_delete AFTER DELETE ON public_log BEGIN
                DELETE FROM public_author_log WHERE author=(SELECT author FROM posts WHERE id=old.post_id) AND seq=old.seq;
            END;
            CREATE TRIGGER IF NOT EXISTS author_log_update AFTER UPDATE ON public_log BEGIN
                DELETE FROM public_author_log WHERE author=(SELECT author FROM posts WHERE id=old.post_id) AND seq=old.seq;
                INSERT INTO public_author_log SELECT author,new.seq,new.post_id FROM posts WHERE id=new.post_id;
            END;")?;
        if !has_author_log {
            db.execute("INSERT INTO public_author_log SELECT p.author,l.seq,l.post_id FROM public_log l JOIN posts p ON p.id=l.post_id", [])?;
        }
        db.execute_batch("COMMIT;")?;
        db.execute(
            "INSERT OR IGNORE INTO settings VALUES('sync_epoch',?)",
            [hex::encode(rand::random::<[u8; 16]>())],
        )?;
        crate::archive::schema(db)?;
        crate::outbox::initialize(db)?;
        crate::revisions::initialize(db)?;
        crate::circles::initialize(db)?;
        crate::connect::initialize(db)?;
        crate::morning::initialize(db)?;
        crate::questions::initialize(db)?;
        crate::public_profile::initialize(db)?;
        Ok(())
    }

    pub(crate) fn finish(&self, tx: rusqlite::Transaction<'_>) -> Result<()> {
        let result = crate::journal::commit(&self.root, tx);
        if result.is_err() {
            self.recovery_required.store(true, Ordering::Release);
        }
        result
    }

    pub(crate) fn write<T>(&self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let mut db = self.connection()?;
        let tx = db.transaction()?;
        let result = f(&tx)?;
        self.finish(tx)?;
        Ok(result)
    }

    pub(crate) fn connection(&self) -> Result<MutexGuard<'_, Connection>> {
        let db = self
            .db
            .lock()
            .map_err(|_| anyhow::anyhow!("Local store lock poisoned"))?;
        ensure!(
            !self.recovery_required.load(Ordering::Acquire),
            "Durable write interrupted; reopen the profile to recover before continuing"
        );
        Ok(db)
    }
    pub(crate) fn uses_legacy_link(&self) -> bool {
        self.keys.uses_legacy_link()
    }

    pub fn identity(&self) -> &Identity {
        &self.identity
    }
    pub fn root(&self) -> &Path {
        &self.root
    }
    pub fn blobs(&self) -> &crate::BlobStore {
        &self.blobs
    }
    pub fn name(&self) -> Result<String> {
        Ok(self.setting("name")?.unwrap_or_else(|| "Anonymous".into()))
    }
    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .connection()?
            .query_row("SELECT value FROM settings WHERE key=?", [key], |r| {
                r.get(0)
            })
            .optional()?)
    }
    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        ensure!(
            matches!(key, "name" | "draft" | "seeding_config" | "circle-sync"),
            "Unknown setting"
        );
        if key == "circle-sync" {
            ensure!(matches!(value, "on" | "off"), "Invalid circle sync setting");
        } else if key == "seeding_config" {
            ensure!(value.len() <= 512, "Seeding configuration too large");
            let config: serde_json::Value = serde_json::from_str(value)?;
            ensure!(
                config.as_object().is_some_and(|v| v.len() == 2)
                    && matches!(
                        config["mode"].as_str(),
                        Some("auto" | "off" | "light" | "full")
                    )
                    && matches!(
                        config["network"].as_str(),
                        Some("unknown" | "metered" | "unmetered")
                    ),
                "Invalid seeding configuration"
            );
        } else if key == "name" {
            ensure!(
                !value.trim().is_empty()
                    && value.len() <= 80
                    && !value.contains(['\0', '\n', '\r']),
                "Choose a name up to 80 bytes"
            );
        } else {
            ensure!(
                value.len() <= crate::document::MAX_BODY,
                "Draft exceeds 256 KiB"
            );
        }
        self.write(|db| {
            db.execute("INSERT INTO settings VALUES(?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value", params![key,value])?;
            Ok(())
        })
    }

    pub(crate) fn insert(db: &Connection, post: &Document) -> Result<bool> {
        let exists: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM posts WHERE id=?)",
            [&post.id],
            |r| r.get(0),
        )?;
        if !exists {
            let raw = crate::archive::stage(db, post)?;
            let reserved = raw.len() + crate::proof::MAX_PROOF_TEXT;
            let (count, bytes): (i64, i64) =
                db.query_row("SELECT posts,bytes FROM usage WHERE singleton=1", [], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })?;
            ensure!(
                count < MAX_POSTS && bytes + reserved as i64 <= MAX_STORED_BYTES,
                "Local post storage limit reached"
            );
            db.execute(
                "INSERT INTO posts VALUES(?,?,?,?,?)",
                params![
                    post.id,
                    post.metadata.author,
                    post.metadata.created_at as i64,
                    raw,
                    reserved as i64
                ],
            )?;
            for attachment in &post.metadata.attachments {
                db.execute(
                    "INSERT INTO attachments VALUES(?,?,?)",
                    params![post.id, attachment.hash, serde_json::to_string(attachment)?],
                )?;
            }
            crate::circles::index(db, post)?;
            crate::revisions::index(db, post)?;
            if post.is_withdrawal() {
                db.execute("UPDATE social_outbox SET status='cancelled',detail='Withdrawn from MDT; retained locally.' WHERE post_id IN (SELECT post_id FROM withdrawn_posts WHERE withdrawal_id=?) AND status IN ('queued','failed','preparing')", [&post.id])?;
            }
        }
        Ok(!exists)
    }

    /// A peer supplying a signed document does not change a local import's
    /// visibility. Only newly received posts join this replica's public log.
    fn insert_peer(db: &Connection, post: &Document) -> Result<bool> {
        let added = Self::insert(db, post)?;
        if added {
            db.execute("INSERT INTO public_log(post_id) VALUES(?)", [&post.id])?;
        }
        Ok(added)
    }

    /// Author-initiated publication grants access to verified bytes in the
    /// same journal transaction as the document and its delivery record.
    pub(crate) fn publish_local(&self, db: &Connection, post: &Document) -> Result<()> {
        ensure!(
            post.metadata.author == self.identity.public_key(),
            "Only your own posts can be published"
        );
        for attachment in &post.metadata.attachments {
            crate::portable::verify_media(&self.blobs.path(&attachment.hash)?, attachment)
                .context("Restore the attachment before publishing")?;
            crate::media::record_public(db, attachment)?;
        }
        db.execute(
            "INSERT OR IGNORE INTO public_log(post_id) VALUES(?)",
            [&post.id],
        )?;
        db.execute(
            "INSERT OR IGNORE INTO outbox VALUES(?,'mdt','available',NULL)",
            [&post.id],
        )?;
        Ok(())
    }

    pub fn publish(&self, body: String, reply_to: Option<String>) -> Result<Document> {
        self.publish_with_attachments(body, reply_to, vec![])
    }
    pub fn publish_with_attachments(
        &self,
        body: String,
        reply_to: Option<String>,
        attachments: Vec<crate::Attachment>,
    ) -> Result<Document> {
        self.publish_once(body, reply_to, attachments, None)
    }

    /// A retry returns the original signed post, even across process restarts.
    /// The fingerprint describes the caller's original request, before handle resolution.
    pub fn published_request(&self, key: &str, fingerprint: &str) -> Result<Option<Document>> {
        ensure!(
            !key.is_empty() && key.len() <= 128 && !key.chars().any(char::is_control),
            "Invalid idempotency key"
        );
        ensure!(valid_id(fingerprint), "Invalid request fingerprint");
        let db = self.connection()?;
        Self::request_in(self.root(), &db, key, fingerprint)
    }

    pub(crate) fn request_in(
        root: &Path,
        db: &Connection,
        key: &str,
        fingerprint: &str,
    ) -> Result<Option<Document>> {
        let row: Option<(String, Option<String>,String)> = db.query_row("SELECT r.fingerprint,p.data,r.post_id FROM publish_requests r LEFT JOIN posts p ON p.id=r.post_id WHERE r.key=?", [key], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional()?;
        row.map(|(saved, raw, id)| {
            ensure!(
                saved == fingerprint,
                "Idempotency key already used for a different request"
            );
            let cached = serde_json::from_str(&raw.context(
                "Previously published file is missing; restore it before retrying this request",
            )?)?;
            crate::library::indexed_document(root, db, &cached, &id)
        })
        .transpose()
    }

    pub fn publish_once(
        &self,
        body: String,
        reply_to: Option<String>,
        attachments: Vec<crate::Attachment>,
        request: Option<(&str, &str)>,
    ) -> Result<Document> {
        self.publish_once_to(body, reply_to, attachments, request, &[])
    }

    pub fn publish_once_to(
        &self,
        body: String,
        reply_to: Option<String>,
        attachments: Vec<crate::Attachment>,
        request: Option<(&str, &str)>,
        destinations: &[crate::outbox::Destination],
    ) -> Result<Document> {
        self.publish_with_ai(body, reply_to, attachments, request, destinations, vec![])
    }

    pub fn publish_with_ai(
        &self,
        body: String,
        reply_to: Option<String>,
        attachments: Vec<crate::Attachment>,
        request: Option<(&str, &str)>,
        destinations: &[crate::outbox::Destination],
        ai: Vec<crate::AiCredit>,
    ) -> Result<Document> {
        self.publish_with_metadata(body, reply_to, attachments, request, destinations, ai, None)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn publish_with_metadata(
        &self,
        body: String,
        reply_to: Option<String>,
        attachments: Vec<crate::Attachment>,
        request: Option<(&str, &str)>,
        destinations: &[crate::outbox::Destination],
        ai: Vec<crate::AiCredit>,
        feedback: Option<crate::FeedbackMetadata>,
    ) -> Result<Document> {
        self.publish_with_interaction(
            body,
            reply_to,
            attachments,
            request,
            destinations,
            ai,
            feedback,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn publish_with_interaction(
        &self,
        body: String,
        reply_to: Option<String>,
        attachments: Vec<crate::Attachment>,
        request: Option<(&str, &str)>,
        destinations: &[crate::outbox::Destination],
        ai: Vec<crate::AiCredit>,
        feedback: Option<crate::FeedbackMetadata>,
        interaction: Option<crate::questions::Interaction>,
    ) -> Result<Document> {
        if let Some((key, fingerprint)) = request
            && let Some(post) = self.published_request(key, fingerprint)?
        {
            return Ok(post);
        }
        for attachment in &attachments {
            ensure!(
                self.blobs.available(attachment),
                "Attachment is not available locally"
            );
        }
        let mut body = body;
        if let Some(parent_id) = &reply_to
            && let Some(audience) = self.post_audience(parent_id)?
        {
            body = audience.attach(&body)?;
        }
        if body.starts_with(crate::circles::PREFIX) {
            ensure!(
                crate::circles::Audience::read(&body).is_some(),
                "Invalid audience directive"
            );
            ensure!(
                destinations.is_empty(),
                "Circle posts can only be published to MDT"
            );
            ensure!(
                !body.lines().skip(1).all(|line| line.trim().is_empty()) || !attachments.is_empty(),
                "Write a post or attach a file"
            );
        }
        let post = Document::create_at(
            &self.identity,
            &self.name()?,
            crate::draft::embed_attachments(body, &attachments),
            reply_to,
            None,
            attachments,
            now(),
            ai,
            feedback,
            interaction,
            None,
        )?;
        let mut db = self.connection()?;
        let tx = db.transaction()?;
        if let Some((key, fingerprint)) = request
            && let Some(post) = Self::request_in(self.root(), &tx, key, fingerprint)?
        {
            return Ok(post);
        }
        crate::questions::check_publish(&tx, &post)?;
        Self::insert(&tx, &post)?;
        if let Some((key, fingerprint)) = request {
            tx.execute(
                "INSERT INTO publish_requests VALUES(?,?,?)",
                params![key, fingerprint, post.id],
            )?;
        }
        self.publish_local(&tx, &post)?;
        tx.execute("DELETE FROM settings WHERE key='draft'", [])?;
        crate::outbox::enqueue(&tx, &post.id, destinations)?;
        self.finish(tx)?;
        drop(db);
        let _ = self.compact_batch(false);
        Ok(post)
    }

    pub fn import_source(&self, body: String, source: Source) -> Result<Option<Document>> {
        self.import_source_with_media(body, source, vec![], now())
    }

    pub fn has_source(&self, platform: &str, account: &str, source_id: &str) -> Result<bool> {
        Ok(self.connection()?.query_row(
            "SELECT EXISTS(SELECT 1 FROM imports WHERE platform=? AND account=? AND source_id=?)",
            params![platform, account, source_id],
            |r| r.get(0),
        )?)
    }

    /// Return the verified source file for an import, not its disposable cached body.
    pub fn imported_source(
        &self,
        platform: &str,
        account: &str,
        source_id: &str,
    ) -> Result<Option<Document>> {
        let id: Option<String> = self
            .connection()?
            .query_row(
                "SELECT post_id FROM imports WHERE platform=? AND account=? AND source_id=?",
                params![platform, account, source_id],
                |r| r.get(0),
            )
            .optional()?;
        id.map(|id| {
            self.get(&id)?
                .context("Imported source file is missing; restore it before retrying")
        })
        .transpose()
    }

    /// Import history with its original date. It remains local until explicitly shared.
    pub fn import_source_with_media(
        &self,
        body: String,
        source: Source,
        attachments: Vec<crate::Attachment>,
        created_at: u64,
    ) -> Result<Option<Document>> {
        for attachment in &attachments {
            ensure!(
                self.blobs.available(attachment),
                "Imported attachment is not available locally"
            );
        }
        let post = Document::create_import(
            &self.identity,
            &self.name()?,
            crate::draft::embed_attachments(body, &attachments),
            source.clone(),
            attachments,
            created_at,
        )?;
        let mut db = self.connection()?;
        let tx = db.transaction()?;
        let exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM imports WHERE platform=? AND account=? AND source_id=?)",
            params![source.platform, source.account, source.post_id],
            |r| r.get(0),
        )?;
        if exists {
            return Ok(None);
        }
        Self::insert(&tx, &post)?;
        tx.execute(
            "INSERT INTO imports VALUES(?,?,?,?)",
            params![source.platform, source.account, source.post_id, post.id],
        )?;
        self.finish(tx)?;
        Ok(Some(post))
    }

    pub fn import_document(&self, file: &str) -> Result<Document> {
        let post = Document::from_markdown(file)?;
        let mut db = self.connection()?;
        let tx = db.transaction()?;
        Self::insert(&tx, &post)?;
        self.finish(tx)?;
        Ok(post)
    }

    pub fn make_public(&self, id: &str) -> Result<()> {
        let post = self.get(id)?.context("Post not found")?;
        ensure!(
            post.metadata.author == self.identity.public_key(),
            "Only your own posts can be published"
        );
        let mut db = self.connection()?;
        let tx = db.transaction()?;
        ensure!(
            !crate::withdrawals::contains(&tx, id)?,
            "Withdrawn content cannot be shared again"
        );
        if let Some(revision) = &post.metadata.revision {
            let valid: bool = tx.query_row(
                "SELECT status='verified' FROM revision_nodes WHERE id=?",
                [id],
                |r| r.get(0),
            )?;
            ensure!(
                valid,
                "Cannot share incomplete or invalid revision ancestry"
            );
            for parent in revision
                .parents
                .iter()
                .chain(std::iter::once(&revision.root))
            {
                ensure!(
                    tx.query_row(
                        "SELECT EXISTS(SELECT 1 FROM public_log WHERE post_id=?)",
                        [parent],
                        |r| r.get::<_, bool>(0)
                    )?,
                    "Share the original and parent versions explicitly before sharing this revision"
                );
            }
        }
        self.publish_local(&tx, &post)?;
        self.finish(tx)?;
        drop(db);
        let _ = self.compact_batch(false);
        Ok(())
    }

    pub fn get(&self, id: &str) -> Result<Option<Document>> {
        let db = self.connection()?;
        let raw: Option<String> = db
            .query_row("SELECT data FROM posts WHERE id=?", [id], |r| r.get(0))
            .optional()?;
        raw.map(|raw| {
            crate::library::indexed_document(self.root(), &db, &serde_json::from_str(&raw)?, id)
        })
        .transpose()
    }

    pub fn feed(
        &self,
        cursor: Option<FeedCursor>,
        following: bool,
        author: Option<&str>,
    ) -> Result<FeedPage> {
        self.filtered_feed(cursor, following, author, None)
    }

    pub fn filtered_feed(
        &self,
        cursor: Option<FeedCursor>,
        following: bool,
        author: Option<&str>,
        tag: Option<&str>,
    ) -> Result<FeedPage> {
        if let Some(t) = tag {
            ensure!(crate::directory::valid_tag(t), "Invalid tag");
        }
        let db = self.connection()?;
        let cursor = cursor.unwrap_or(FeedCursor {
            created_at: 9_007_199_254_740_991,
            id: "~".into(),
        });
        let mut query = db.prepare_cached(&FeedQuery::Chronological.sql())?;
        let raw = query.query_map(
            params![
                cursor.created_at.min(i64::MAX as u64) as i64,
                cursor.id,
                following,
                self.identity.public_key(),
                author,
                tag,
                i64::MAX
            ],
            |r| r.get::<_, String>(0),
        )?;
        let mut posts = Vec::new();
        for row in raw {
            let doc: Document = serde_json::from_str(&row?)?;
            if tag.is_none_or(|t| crate::directory::tags(&doc.body).contains(t)) {
                posts.push(crate::archive::hydrate(self.root(), &db, doc)?);
                if posts.len() == 51 {
                    break;
                }
            }
        }
        let more = posts.len() > 50;
        posts.truncate(50);
        let next = if more {
            posts.last().map(|p| FeedCursor {
                created_at: p.metadata.created_at,
                id: p.id.clone(),
            })
        } else {
            None
        };
        Ok(FeedPage { posts, next })
    }

    pub fn follow(&self, author: &str, name: &str, enabled: bool) -> Result<()> {
        ensure!(valid_id(author) && name.len() <= 80, "Invalid contact");
        self.write(|db| {
            // Keep this choice in the private profile journal. Tracker matches
            // may arrive after an unfollow or be cleared on a tracker change.
            let opt_out = format!("unfollowed:{author}");
            if enabled {
                db.execute("DELETE FROM settings WHERE key=?", [opt_out])?;
                db.execute("INSERT INTO follows VALUES(?,?) ON CONFLICT(author) DO UPDATE SET name=excluded.name", params![author,name])?;
            } else {
                db.execute("INSERT OR IGNORE INTO settings VALUES(?,'1')", [opt_out])?;
                db.execute("DELETE FROM follows WHERE author=?", [author])?;
                crate::connect::unfollow(db, author)?;
            }
            Ok(())
        })
    }

    /// Imported connections can add a follow only if the user has not already
    /// chosen a name or opted out. Check and insert in the same transaction.
    pub fn follow_discovered(&self, author: &str, handle: &str) -> Result<()> {
        ensure!(valid_id(author), "Invalid contact");
        // A verified social handle can be longer than a local display name.
        let name = &handle[..handle.floor_char_boundary(80)];
        self.write(|db| {
            db.execute(
                "INSERT OR IGNORE INTO follows(author,name)
                 SELECT ?1,?2 WHERE NOT EXISTS(SELECT 1 FROM settings WHERE key=?3)
                 AND NOT EXISTS(SELECT 1 FROM blocked WHERE author=?1)",
                params![author, name, format!("unfollowed:{author}")],
            )?;
            Ok(())
        })
    }

    pub fn follows(&self) -> Result<Vec<Contact>> {
        let db = self.connection()?;
        Ok(db
            .prepare("SELECT author,name FROM follows ORDER BY name")?
            .query_map([], |r| {
                Ok(Contact {
                    author: r.get(0)?,
                    name: r.get(1)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }
    pub fn block(&self, author: &str) -> Result<()> {
        ensure!(valid_id(author), "Invalid public key");
        self.write(|db| {
            db.execute("INSERT OR IGNORE INTO blocked VALUES(?)", [author])?;
            crate::connect::forget(db, author)?;
            Ok(())
        })
    }
    pub fn is_blocked(&self, author: &str) -> Result<bool> {
        Ok(self.connection()?.query_row(
            "SELECT EXISTS(SELECT 1 FROM blocked WHERE author=?)",
            [author],
            |row| row.get(0),
        )?)
    }
    pub fn deliveries(&self) -> Result<Vec<Delivery>> {
        let db = self.connection()?;
        Ok(db.prepare("SELECT post_id,destination,status,detail FROM outbox ORDER BY rowid DESC LIMIT 100")?.query_map([], |r| Ok(Delivery {post_id:r.get(0)?,destination:r.get(1)?,status:r.get(2)?,detail:r.get(3)?}))?.collect::<rusqlite::Result<_>>()?)
    }

    pub fn public_attachment(&self, hash: &str) -> Result<Option<crate::Attachment>> {
        let db = self.connection()?;
        let Some(size) = crate::media::public_size(&db, hash)? else {
            return Ok(None);
        };
        self.active_attachment(&db, hash, size)
    }

    pub(crate) fn active_attachment(
        &self,
        db: &Connection,
        hash: &str,
        size: i64,
    ) -> Result<Option<crate::Attachment>> {
        let raw: Option<(String, String)> = db
            .query_row(
                "SELECT p.id,p.data FROM attachments a JOIN public_log l ON l.post_id=a.post_id
                 JOIN posts p ON p.id=a.post_id
                 WHERE a.hash=? AND json_extract(a.manifest,'$.size')=?
                 AND NOT EXISTS(SELECT 1 FROM withdrawn_posts w WHERE w.post_id=p.id)
                 AND NOT EXISTS(SELECT 1 FROM blocked b WHERE b.author=p.author) LIMIT 1",
                params![hash, size],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        raw.map(|(id, raw)| {
            let post = crate::library::indexed_document(
                self.root(),
                db,
                &serde_json::from_str(&raw)?,
                &id,
            )?;
            post.metadata
                .attachments
                .into_iter()
                .find(|attachment| attachment.hash == hash && attachment.size as i64 == size)
                .context("Attachment absent from authoritative post")
        })
        .transpose()
    }

    pub fn open_public_media(&self, hash: &str) -> Result<(File, u64)> {
        let attachment = self
            .public_attachment(hash)?
            .context("Attachment is not public")?;
        let file = crate::portable::open_verified(&self.blobs.path(hash)?, &attachment)?;
        Ok((file, attachment.size))
    }

    pub fn missing_media(&self) -> Result<Vec<crate::Attachment>> {
        self.missing_media_for(None)
    }

    pub fn missing_media_by_author(&self, author: &str) -> Result<Vec<crate::Attachment>> {
        ensure!(crate::document::valid_id(author), "Invalid author");
        self.missing_media_for(Some(author))
    }

    // Routine sync polls check receipts and lengths. Explicit fetches verify
    // individual digests so a poll never has to hash the whole library.
    fn missing_media_for(&self, author: Option<&str>) -> Result<Vec<crate::Attachment>> {
        let db = self.connection()?;
        let sql = match author {
            Some(_) => {
                "SELECT DISTINCT a.manifest FROM public_author_log l JOIN attachments a ON a.post_id=l.post_id WHERE l.author=? AND NOT EXISTS(SELECT 1 FROM withdrawn_posts w WHERE w.post_id=l.post_id) AND NOT EXISTS(SELECT 1 FROM blocked b WHERE b.author=l.author)"
            }
            None => {
                "SELECT DISTINCT a.manifest FROM attachments a JOIN public_log l ON l.post_id=a.post_id JOIN posts p ON p.id=a.post_id WHERE NOT EXISTS(SELECT 1 FROM withdrawn_posts w WHERE w.post_id=p.id) AND NOT EXISTS(SELECT 1 FROM blocked b WHERE b.author=p.author)"
            }
        };
        let mut query = db.prepare(sql)?;
        let mut missing = Vec::new();
        for row in query.query_map(rusqlite::params_from_iter(author), |r| {
            r.get::<_, String>(0)
        })? {
            let attachment: crate::Attachment = serde_json::from_str(&row?)?;
            if !crate::media::is_public(&db, &attachment)? || !self.blobs.available(&attachment) {
                missing.push(attachment);
            }
            if missing.len() == MAX_SYNC_MEDIA {
                break;
            }
        }
        Ok(missing)
    }

    pub fn public_page(&self, after: u64) -> Result<SyncPage> {
        self.public_page_for(after, None)
    }

    pub fn public_author_page(&self, author: &str, after: u64) -> Result<SyncPage> {
        ensure!(crate::document::valid_id(author), "Invalid author");
        self.public_page_for(after, Some(author))
    }

    fn public_page_for(&self, after: u64, author: Option<&str>) -> Result<SyncPage> {
        ensure!(after <= i64::MAX as u64, "Invalid sync cursor");
        let db = self.connection()?;
        let sql = match author {
            Some(_) => {
                "SELECT l.seq,p.data,p.id FROM public_author_log l JOIN posts p ON p.id=l.post_id WHERE l.author=?2 AND l.seq>?1 AND NOT EXISTS(SELECT 1 FROM withdrawn_posts w WHERE w.post_id=p.id) AND NOT EXISTS(SELECT 1 FROM blocked b WHERE b.author=l.author) ORDER BY l.seq LIMIT ?3"
            }
            None => {
                "SELECT l.seq,p.data,p.id FROM public_log l JOIN posts p ON p.id=l.post_id WHERE l.seq>?1 AND NOT EXISTS(SELECT 1 FROM withdrawn_posts w WHERE w.post_id=p.id) AND NOT EXISTS(SELECT 1 FROM blocked b WHERE b.author=p.author) AND ?2 IS NULL ORDER BY l.seq LIMIT ?3"
            }
        };
        let mut query = db.prepare_cached(sql)?;
        let mut rows = query.query(params![after as i64, author, (MAX_SYNC_POSTS + 1) as i64])?;
        let mut posts = Vec::new();
        let mut bytes = 0;
        let mut next = after;
        let mut more = false;
        while let Some(row) = rows.next()? {
            // The index stores an empty signature. Reserve the proof exactly
            // once, using the same byte budget as Document::verify.
            let raw = row.get_ref(1)?.as_str()?;
            let reserved = raw.len() + crate::proof::MAX_PROOF_TEXT;
            ensure!(
                reserved <= crate::document::MAX_FILE,
                "Oversized indexed post"
            );
            if posts.len() == MAX_SYNC_POSTS || bytes + reserved > crate::document::MAX_FILE {
                more = true;
                break;
            }
            bytes += reserved;
            next = row.get::<_, i64>(0)? as u64;
            posts.push(crate::library::indexed_document(
                self.root(),
                &db,
                &serde_json::from_str(raw)?,
                row.get_ref(2)?.as_str()?,
            )?);
        }
        Ok(SyncPage { posts, next, more })
    }

    /// Accept an explicitly public document fetched from a peer or gateway.
    pub fn receive_public(&self, post: &Document) -> Result<bool> {
        post.verify()?;
        ensure!(
            post.metadata.created_at <= now() + 300,
            "Peer post is dated in the future"
        );
        let mut db = self.connection()?;
        let tx = db.transaction()?;
        let blocked: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM blocked WHERE author=?)",
            [&post.metadata.author],
            |r| r.get(0),
        )?;
        ensure!(!blocked, "Author is blocked");
        let added = Self::insert_peer(&tx, post)?;
        self.finish(tx)?;
        Ok(added)
    }

    pub fn peer_cursor(&self, peer: &str) -> Result<u64> {
        Ok(self
            .connection()?
            .query_row(
                "SELECT cursor FROM peer_cursors WHERE peer=?",
                [peer],
                |r| r.get::<_, i64>(0),
            )
            .optional()?
            .unwrap_or(0) as u64)
    }
    /// Verify the whole batch before the atomic insert/cursor commit. A failed batch
    /// never advances the cursor, so retrying cannot silently skip a rejected event.
    pub fn ingest_page(&self, peer: &str, previous: u64, page: &SyncPage) -> Result<usize> {
        ensure!(
            page.posts.len() <= MAX_SYNC_POSTS
                && page.next >= previous
                && page.next <= i64::MAX as u64,
            "Invalid peer page"
        );
        ensure!(
            (!page.more && page.posts.is_empty()) || page.next > previous,
            "Non-advancing peer cursor"
        );
        ensure!(
            serde_json::to_vec(page)?.len() <= MAX_SYNC_FRAME,
            "Peer page exceeds byte limit"
        );
        for post in &page.posts {
            post.verify()?;
            ensure!(
                post.metadata.created_at <= now() + 300,
                "Peer post is dated in the future"
            );
        }
        let mut db = self.connection()?;
        let tx = db.transaction()?;
        let mut added = 0;
        for post in &page.posts {
            let blocked: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM blocked WHERE author=?)",
                [&post.metadata.author],
                |r| r.get(0),
            )?;
            if !blocked {
                added += usize::from(Self::insert_peer(&tx, post)?);
            }
        }
        // An idle poll must not append a journal transaction or fsync the disk.
        if page.next > 0 {
            tx.execute("INSERT INTO peer_cursors VALUES(?,?) ON CONFLICT(peer) DO UPDATE SET cursor=excluded.cursor WHERE excluded.cursor>peer_cursors.cursor", params![peer,page.next as i64])?;
        }
        self.finish(tx)?;
        Ok(added)
    }
}
