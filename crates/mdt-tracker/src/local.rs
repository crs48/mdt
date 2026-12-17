//! Device-side tracker state and cursors. Private contacts never cross this boundary.
mod fallback;
pub use fallback::BackupStatus;

use crate::{
    client::Client,
    protocol::{AccountQuery, Announcement, Binding, Match, PublicPost},
};
use anyhow::{Context, Result, ensure};
use mdt_core::file_index::{Collection, FileIndex};
use mdt_core::{Store, now};
use mdt_social::{Social, graph::Graph};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::{
    path::Path,
    sync::{Mutex, MutexGuard},
};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Config {
    pub url: String,
    pub enabled: bool,
    pub cache_posts: bool,
    pub sync_connections: bool,
    #[serde(default = "default_backup")]
    pub bluesky_fallback: bool,
}
fn default_backup() -> bool {
    true
}
const DEFAULT_TRACKER: &str = "https://tracker.mdt.sh";
fn current_tracker_url(url: &str) -> &str {
    match url {
        "https://mdt.sh" | "https://mdt.sh/" => DEFAULT_TRACKER,
        _ => url,
    }
}
impl Default for Config {
    fn default() -> Self {
        Self {
            url: current_tracker_url(option_env!("MDT_TRACKER_URL").unwrap_or(DEFAULT_TRACKER))
                .into(),
            enabled: false,
            cache_posts: true,
            sync_connections: true,
            bluesky_fallback: true,
        }
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Progress {
    pub status: String,
    pub detail: String,
    pub checked_at: u64,
    pub announced: usize,
    pub cached: usize,
    pub matched: usize,
    pub received: usize,
    pub media_received: usize,
    /// Peers we attempted but could not fully sync in this batch.
    #[serde(default)]
    pub sync_pending: usize,
    #[serde(default)]
    pub warnings: Vec<String>,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub primary_error: Option<String>,
    #[serde(default)]
    pub bluesky: BackupStatus,
}
#[derive(Serialize)]
pub struct ConnectionMatch {
    pub binding: Binding,
    pub new: bool,
    pub first_seen: u64,
    pub last_sync: u64,
}
#[derive(Serialize)]
pub struct Snapshot {
    pub config: Config,
    pub progress: Progress,
    pub matches: Vec<ConnectionMatch>,
    pub busy: bool,
}
pub struct Discovery {
    db: Mutex<FileIndex>,
    busy: tokio::sync::Mutex<()>,
}
const COLLECTIONS: &[Collection] = &[
    Collection {
        name: "settings",
        columns: &["key", "value"],
        keys: 1,
        json: &["value"],
    },
    Collection {
        name: "matches",
        columns: &[
            "author",
            "data",
            "first_seen",
            "last_sync",
            "seen",
            "following",
        ],
        keys: 1,
        json: &["data"],
    },
    Collection {
        name: "cached_posts",
        columns: &["id"],
        keys: 1,
        json: &[],
    },
];
impl Discovery {
    pub fn open(root: &Path) -> Result<Self> {
        let db = FileIndex::open(root,"discovery","discovery.sqlite","
            CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY,value TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS matches(author TEXT PRIMARY KEY,data TEXT NOT NULL,first_seen INTEGER NOT NULL,last_sync INTEGER NOT NULL DEFAULT 0,seen INTEGER NOT NULL DEFAULT 0,following INTEGER NOT NULL DEFAULT 0);
            CREATE TABLE IF NOT EXISTS cached_posts(id TEXT PRIMARY KEY);",COLLECTIONS)?;
        let discovery = Self {
            db: Mutex::new(db),
            busy: tokio::sync::Mutex::new(()),
        };
        let mut config = discovery.config()?;
        let url = current_tracker_url(&config.url).to_owned();
        if config.url != url {
            config.url = url;
            // Same public tracker, new hostname. Retain existing matches and consent.
            discovery.save("config", &config)?;
        }
        Ok(discovery)
    }
    fn db(&self) -> Result<MutexGuard<'_, FileIndex>> {
        self.db
            .lock()
            .map_err(|_| anyhow::anyhow!("Discovery state lock poisoned"))
    }
    fn setting<T: serde::de::DeserializeOwned + Default>(&self, key: &str) -> Result<T> {
        let raw: Option<String> = self
            .db()?
            .read()?
            .query_row("SELECT value FROM settings WHERE key=?", [key], |row| {
                row.get(0)
            })
            .optional()?;
        raw.map(|raw| serde_json::from_str(&raw).map_err(Into::into))
            .unwrap_or_else(|| Ok(T::default()))
    }
    fn save<T: Serialize>(&self, key: &str, value: &T) -> Result<()> {
        self.db()?.write(|db| {
            db.execute("INSERT INTO settings VALUES(?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value WHERE value<>excluded.value",params![key,serde_json::to_string(value)?])?;
            Ok(())
        })
    }
    pub fn rebuild(&self) -> Result<()> {
        let _guard = self
            .busy
            .try_lock()
            .context("Wait for discovery to finish before rebuilding")?;
        self.db()?.rebuild()
    }
    pub fn config(&self) -> Result<Config> {
        self.setting("config")
    }
    pub fn configure(&self, mut config: Config) -> Result<()> {
        let _guard = self
            .busy
            .try_lock()
            .context("Wait for the current discovery run to finish")?;
        config.url = current_tracker_url(&config.url).into();
        Client::new(&config.url)?;
        let reset = config.url != self.config()?.url;
        self.db()?.write(|db| {
            if reset {db.execute_batch("DELETE FROM settings WHERE key NOT LIKE 'bluesky_%'; DELETE FROM matches; DELETE FROM cached_posts;")?;}
            db.execute("INSERT INTO settings VALUES('config',?) ON CONFLICT(key) DO UPDATE SET value=excluded.value WHERE value<>excluded.value",[serde_json::to_string(&config)?])?;
            Ok(())
        })
    }
    pub fn snapshot(&self) -> Result<Snapshot> {
        let db = self.db()?;
        let rows=db.read()?.prepare("SELECT data,seen,first_seen,last_sync FROM matches ORDER BY first_seen DESC,author LIMIT 200")?
            .query_map([],|row|Ok((row.get::<_,String>(0)?,row.get::<_,bool>(1)?,row.get::<_,i64>(2)?,row.get::<_,i64>(3)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
        drop(db);
        let matches = rows
            .into_iter()
            .map(|(raw, seen, first, last)| {
                Ok(ConnectionMatch {
                    binding: serde_json::from_str(&raw)?,
                    new: !seen,
                    first_seen: first as u64,
                    last_sync: last as u64,
                })
            })
            .collect::<Result<_>>()?;
        let busy = self.busy.try_lock().is_err();
        let mut progress: Progress = self.setting("progress")?;
        if !busy && progress.status == "checking" {
            progress.status = "interrupted".into();
            progress.detail =
                "The last check was interrupted. Discovery will resume from its saved cursors."
                    .into();
        }
        Ok(Snapshot {
            config: self.config()?,
            progress,
            matches,
            busy,
        })
    }
    pub fn retry_identity(&self) -> Result<()> {
        self.save("identity_retry_required", &false)?;
        self.save("bluesky_publish_attempt", &0u64)
    }
    pub fn mark_seen(&self) -> Result<()> {
        self.db()?.write(|db| {
            db.execute("UPDATE matches SET seen=1 WHERE seen=0", [])?;
            Ok(())
        })
    }
    /// A successful sync can refresh an existing match but never creates one.
    pub fn record_sync(&self, author: &str) -> Result<()> {
        self.db()?.write(|db| {
            db.execute(
                "UPDATE matches SET last_sync=? WHERE author=?",
                params![now() as i64, author],
            )?;
            Ok(())
        })
    }
    fn record_download(&self, progress: &mut Progress, result: mdt_net::SyncResult) -> Result<()> {
        progress.received += result.received;
        progress.media_received += result.media_received;
        if result.caught_up && result.media_pending == 0 {
            self.record_sync(&result.author)?;
        } else {
            progress.sync_pending += 1;
        }
        Ok(())
    }
    pub fn client(&self) -> Result<Client> {
        let config = self.config()?;
        ensure!(config.enabled, "Enable tracker discovery in Your network");
        Client::new(&config.url)
    }

    pub async fn tick(
        &self,
        store: &Store,
        social: &Social,
        node: &mdt_net::Node,
        local_only: bool,
    ) -> Result<Progress> {
        let _guard = self
            .busy
            .try_lock()
            .context("Discovery is already running")?;
        let config = self.config()?;
        ensure!(config.enabled, "Tracker discovery is disabled");
        let mut progress = Progress {
            status: "checking".into(),
            checked_at: now(),
            ..Default::default()
        };
        self.save("progress", &progress)?;
        let result = tokio::time::timeout(
            std::time::Duration::from_secs(180),
            // The provider SDK futures are large. Keep discovery phases off the
            // daemon's standard Tokio worker stack instead of growing that stack.
            Box::pin(self.run(store, social, node, local_only, &mut progress)),
        )
        .await;
        match result {
            Ok(Ok(())) => {}
            Ok(Err(error)) => progress.warnings.push(format!("{error:#}")),
            Err(_) => progress.warnings.push(
                "Discovery time limit reached; the next check resumes saved progress.".into(),
            ),
        }
        let pending = progress.sync_pending;
        if pending > 0 {
            let peers = if pending == 1 { "peer" } else { "peers" };
            progress.warnings.push(format!(
                "Sync is incomplete for {pending} {peers}. MDT will retry during discovery."
            ));
        }
        progress.status = if progress.warnings.is_empty() {
            if progress.source == "bluesky" {
                "fallback"
            } else {
                "connected"
            }
        } else {
            "needs_attention"
        }
        .into();
        progress.detail = if progress.source == "bluesky" && progress.warnings.is_empty() {
            "Using Bluesky fallback discovery. Public tracker search and caching are unavailable; verified peers can still exchange posts and media.".into()
        } else if progress.warnings.is_empty() {
            "Discovery check complete.".into()
        } else {
            progress.warnings.join(" · ")
        };
        self.save("progress", &progress)?;
        Ok(progress)
    }
    async fn run_primary(
        &self,
        store: &Store,
        social: &Social,
        node: &mdt_net::Node,
        local_only: bool,
        config: &Config,
        progress: &mut Progress,
    ) -> Result<()> {
        let client = Client::new(&config.url)?;
        ensure!(
            tokio::time::timeout(std::time::Duration::from_secs(5), client.info())
                .await
                .context("Tracker health check timed out")??["protocol"]
                == "mdt.tracker/1",
            "This URL is not an MDT tracker"
        );
        // Independent stages: a relay outage must not stop caching or finding friends.
        if let Err(error) = self
            .announce(store, node, local_only, &client, progress)
            .await
        {
            progress
                .warnings
                .push(format!("Peer availability: {error:#}"));
        }
        if config.cache_posts
            && let Err(error) = self.cache(store, &client, progress).await
        {
            progress.warnings.push(format!("Public cache: {error:#}"));
        }
        let settings = social.snapshot()?.settings;
        let last_link: u64 = self.setting("last_bluesky_link")?;
        let identity_retry_required: bool = self.setting("identity_retry_required")?;
        if identity_retry_required {
            progress.warnings.push("Bluesky needs access to your saved sign-in. Retry setup (or Discover) and allow the OS credential prompt, or refresh Bluesky sign-in in Profile.".into());
        }
        if !identity_retry_required
            && settings.accounts.contains_key("bluesky")
            && last_link + 12 * 3600 < now()
            && !social.snapshot()?.busy
        {
            let link = async {
                let proof = social.publish_identity_proof().await?;
                client
                    .link_bluesky(&proof.claim.did, &proof.claim.author)
                    .await?;
                self.save("last_bluesky_link", &now())
            }
            .await;
            if let Err(error) = link {
                if error
                    .chain()
                    .any(|cause| cause.is::<mdt_social::credentials::Error>())
                {
                    self.save("identity_retry_required", &true)?;
                    progress.warnings.push("Bluesky could not access your saved sign-in. Retry setup (or Discover) and allow the OS credential prompt, or refresh Bluesky sign-in in Profile.".into());
                } else {
                    progress
                        .warnings
                        .push(format!("Bluesky identity: {error:#}"));
                }
            }
        }
        for (platform, account) in &settings.accounts {
            let key = format!("graph:{platform}:{}", account.id);
            let after: Option<String> = self.setting(&key)?;
            let page =
                Graph::open(store.root())?.page(platform, &account.id, after.as_deref(), 100)?;
            if !page.connections.is_empty() {
                let queries = page
                    .connections
                    .iter()
                    .map(|edge| AccountQuery {
                        platform: platform.clone(),
                        account: edge.person.id.clone(),
                    })
                    .collect();
                for found in client.lookup(queries).await? {
                    let following = page
                        .connections
                        .iter()
                        .any(|edge| edge.person.id == found.binding.account && edge.following);
                    self.accept_match(
                        store,
                        found,
                        following && config.sync_connections,
                        progress,
                    )?;
                }
            }
            self.save(&key, &page.next)?;
        }
        let after: String = self.setting("contact_cursor")?;
        let handles =
            mdt_social::contacts::Contacts::open(store.root())?.public_handles(&after, 10)?;
        let mut queries = Vec::new();
        for (platform, handle) in &handles {
            if platform == "bluesky" {
                if let Ok(Ok(identity)) = tokio::time::timeout(
                    std::time::Duration::from_secs(5),
                    social.http.bluesky_identity(handle),
                )
                .await
                {
                    queries.push(AccountQuery {
                        platform: platform.clone(),
                        account: identity.did,
                    });
                }
            } else {
                queries.push(AccountQuery {
                    platform: "x_alias".into(),
                    account: mdt_social::aliases::x_hash(handle)?,
                });
            }
        }
        if !queries.is_empty() {
            for found in client.lookup(queries).await? {
                self.accept_match(store, found, false, progress)?;
            }
        }
        self.save(
            "contact_cursor",
            &if handles.len() == 10 {
                handles
                    .last()
                    .map(|(platform, handle)| format!("{platform}:{handle}"))
                    .unwrap_or_default()
            } else {
                String::new()
            },
        )?;
        // Refresh and synchronize existing MDT follows even when their source graph page is elsewhere.
        if config.sync_connections {
            let cursor: usize = self.setting("follow_cursor")?;
            let follows = store.follows()?;
            let cursor = if cursor >= follows.len() { 0 } else { cursor };
            for (offset, contact) in follows.iter().skip(cursor).take(8).enumerate() {
                // Advance before network I/O so an unavailable peer cannot starve the rest.
                self.save("follow_cursor", &(cursor + offset + 1))?;
                if store.is_blocked(&contact.author)? {
                    continue;
                }
                if let Some(presence) = client.presence(&contact.author).await? {
                    match tokio::time::timeout(
                        std::time::Duration::from_secs(15),
                        node.sync(&presence.presence.ticket),
                    )
                    .await
                    {
                        Ok(Ok(result)) => self.record_download(progress, result)?,
                        _ => progress.sync_pending += 1,
                    }
                }
            }
            self.save(
                "follow_cursor",
                &if cursor + 8 >= follows.len() {
                    0
                } else {
                    cursor + 8
                },
            )?;
        }
        Ok(())
    }
    async fn announce(
        &self,
        store: &Store,
        node: &mdt_net::Node,
        local_only: bool,
        client: &Client,
        progress: &mut Progress,
    ) -> Result<()> {
        // A phone on battery can use discovery and publish through the cache,
        // but must not advertise itself as a peer that serves content.
        if node.seeding_status().limits.connections == 0 {
            return Ok(());
        }
        let ticket = if local_only {
            node.ticket()?
        } else {
            node.public_ticket().await?
        };
        let last: u64 = self.setting("last_announcement")?;
        let cursor = if now().saturating_sub(last) > 86400 {
            0
        } else {
            self.setting("public_cursor")?
        };
        let page = store.public_page(cursor)?;
        let announcement = Announcement::create(
            store.identity(),
            ticket,
            page.posts.iter().map(|post| post.id.clone()).collect(),
            now(),
        )?;
        client.announce(&announcement).await?;
        progress.announced = page.posts.len();
        self.save("public_cursor", &if page.more { page.next } else { 0 })?;
        self.save("last_announcement", &now())
    }
    async fn cache(&self, store: &Store, client: &Client, progress: &mut Progress) -> Result<()> {
        let cursor: u64 = self.setting("cache_cursor")?;
        let page = store.public_page(cursor)?;
        for post in &page.posts {
            if post.metadata.author != store.identity().public_key() {
                continue;
            }
            let cached: bool = self.db()?.read()?.query_row(
                "SELECT EXISTS(SELECT 1 FROM cached_posts WHERE id=?)",
                [&post.id],
                |row| row.get(0),
            )?;
            if cached {
                continue;
            }
            // At most 36 writes per batch including eight media files per post.
            if progress.cached == 4 {
                return Ok(());
            }
            client
                .cache_post(&PublicPost::create(store.identity(), post.clone())?)
                .await?;
            for attachment in &post.metadata.attachments {
                client.upload_media(store, attachment).await?;
            }
            self.db()?.write(|db| {
                db.execute("INSERT OR IGNORE INTO cached_posts VALUES(?)", [&post.id])?;
                Ok(())
            })?;
            progress.cached += 1;
        }
        self.save("cache_cursor", &if page.more { page.next } else { 0 })
    }
    fn accept_match(
        &self,
        store: &Store,
        found: Match,
        following: bool,
        progress: &mut Progress,
    ) -> Result<()> {
        let binding = &found.binding;
        if binding.author == store.identity().public_key() || store.is_blocked(&binding.author)? {
            return Ok(());
        }
        if let Some(presence) = &found.presence {
            self.remember_peer(presence)?;
        }
        let previous: Option<(bool, String)> = self
            .db()?
            .read()?
            .query_row(
                "SELECT following,data FROM matches WHERE author=?",
                [&binding.author],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        if following && previous.as_ref().is_none_or(|(old, _)| !*old) {
            store.follow_discovered(&binding.author, &binding.handle)?;
        }
        // Prefer a verified canonical Bluesky binding over its supplemental X alias.
        let retained = if binding.platform == "x" {
            previous
                .as_ref()
                .and_then(|(_, raw)| serde_json::from_str::<Binding>(raw).ok())
                .filter(|b| b.platform == "bluesky" && b.expires_at > now())
                .unwrap_or_else(|| binding.clone())
        } else {
            binding.clone()
        };
        self.db()?.write(|db| {db.execute("INSERT INTO matches(author,data,first_seen,following) VALUES(?,?,?,?) ON CONFLICT(author) DO UPDATE SET data=excluded.data,following=max(matches.following,excluded.following) WHERE matches.data<>excluded.data OR excluded.following>matches.following",params![binding.author,serde_json::to_string(&retained)?,now() as i64,following])?;Ok(())})?;
        if previous.is_none() {
            progress.matched += 1;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn friend(author: &str) -> Match {
        Match {
            binding: Binding {
                platform: "bluesky".into(),
                account: "did:plc:abcdefghijklmnopqrstuvwx".into(),
                handle: "friend.test".into(),
                author: author.to_owned(),
                verified_at: now(),
                expires_at: now() + 86400,
                alias: None,
                proof: None,
            },
            presence: None,
        }
    }

    #[test]
    fn discovery_preserves_local_names_and_unfollows_across_tracker_changes() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::open(dir.path())?;
        let discovery = Discovery::open(store.root())?;
        let author = "a".repeat(64);
        let mut progress = Progress::default();

        store.follow(&author, "Local name", true)?;
        discovery.accept_match(&store, friend(&author), true, &mut progress)?;
        assert_eq!(store.follows()?[0].name, "Local name");
        store.follow(&author, "", false)?;
        drop(store);
        let store = Store::open(dir.path())?;
        store.rebuild_index()?;
        discovery.configure(Config {
            url: "http://127.0.0.1:3210".into(),
            enabled: true,
            ..Config::default()
        })?;
        assert!(discovery.snapshot()?.matches.is_empty());
        discovery.accept_match(&store, friend(&author), true, &mut progress)?;
        assert!(store.follows()?.is_empty());
        assert_eq!(discovery.snapshot()?.matches.len(), 1);

        // The preference applies to this author only. Other imported follows
        // still work, and the user can explicitly follow this friend again.
        let mut other = friend(&"b".repeat(64));
        other.binding.handle = format!("{}.{}.test", "b".repeat(50), "c".repeat(50));
        discovery.accept_match(&store, other, true, &mut progress)?;
        assert_eq!(store.follows()?.len(), 1);
        assert_eq!(store.follows()?[0].name.len(), 80);
        store.follow(&author, "Friend", true)?;
        assert_eq!(store.follows()?.len(), 2);
        Ok(())
    }

    #[test]
    fn direct_sync_only_timestamps_an_existing_match() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let discovery = Discovery::open(store.root()).unwrap();
        let author = "a".repeat(64);
        discovery
            .accept_match(&store, friend(&author), false, &mut Progress::default())
            .unwrap();
        discovery.record_sync(&"b".repeat(64)).unwrap();
        assert_eq!(discovery.snapshot().unwrap().matches[0].last_sync, 0);
        let start = now();
        discovery.record_sync(&author).unwrap();
        drop(discovery);
        let reopened = Discovery::open(store.root()).unwrap();
        let matches = reopened.snapshot().unwrap().matches;
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].binding.author, author);
        assert!((start..=now()).contains(&matches[0].last_sync));
        assert!(matches[0].new);
        assert!(store.follows().unwrap().is_empty());
    }

    #[cfg(feature = "server")]
    #[tokio::test]
    async fn discovery_reports_refused_and_incomplete_sync_until_media_arrives() -> Result<()> {
        use mdt_net::{Node, seeding};
        use std::sync::Arc;

        let dir = tempfile::tempdir()?;
        let source = Arc::new(Store::open(&dir.path().join("source"))?);
        let reader = Arc::new(Store::open(&dir.path().join("reader"))?);
        let author = source.identity().public_key();
        let file = dir.path().join("hello.txt");
        std::fs::write(&file, "A file that will become available later")?;
        let media = source.blobs().import(&file)?;
        let post = source.publish_with_attachments("Hello".into(), None, vec![media.clone()])?;
        let writer = Node::start(source.clone(), true).await?;
        let node = Node::start(reader.clone(), true).await?;
        let server = crate::server::Server::open(&dir.path().join("tracker"))?;
        server.registry.announce(
            &Announcement::create(
                source.identity(),
                writer.ticket()?,
                vec![post.id.clone()],
                now(),
            )?,
            now(),
        )?;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let url = format!("http://{}", listener.local_addr()?);
        let app = crate::server::router(server, dir.path().join("web"));
        let task = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let social = Social::open(reader.clone(), Arc::new(|_| {}))?;
        let discovery = Discovery::open(reader.root())?;
        discovery.configure(Config {
            url,
            enabled: true,
            cache_posts: false,
            sync_connections: true,
            bluesky_fallback: false,
        })?;
        discovery.accept_match(&reader, friend(&author), true, &mut Progress::default())?;
        let check = || discovery.tick(&reader, &social, &node, true);

        // The writer stopped serving after announcing its ticket.
        writer
            .configure_seeding(seeding::Config {
                mode: seeding::Mode::Off,
                ..Default::default()
            })
            .await?;
        let refused = check().await?;
        assert_eq!(refused.status, "needs_attention");
        assert_eq!(refused.sync_pending, 1);
        assert!(refused.detail.contains("incomplete for 1 peer"));
        assert_eq!(refused.received, 0);
        assert_eq!(discovery.snapshot()?.matches[0].last_sync, 0);

        // Keep partial progress but don't mark the peer as synced.
        std::fs::remove_file(source.blobs().path(&media.hash)?)?;
        writer.configure_seeding(seeding::Config::default()).await?;
        let partial = check().await?;
        assert_eq!(partial.status, "needs_attention");
        assert_eq!(partial.sync_pending, 1);
        assert_eq!((partial.received, partial.media_received), (1, 0));
        assert_eq!(discovery.snapshot()?.matches[0].last_sync, 0);

        source.blobs().import(&file)?;
        let complete = check().await?;
        assert_eq!(complete.status, "connected", "{}", complete.detail);
        assert_eq!(complete.sync_pending, 0);
        assert_eq!((complete.received, complete.media_received), (0, 1));
        assert!(reader.blobs().available(&media));
        assert!(discovery.snapshot()?.matches[0].last_sync > 0);
        writer.close().await;
        node.close().await;
        task.abort();
        Ok(())
    }

    #[cfg(feature = "server")]
    #[tokio::test]
    async fn verified_imported_connections_auto_follow_sync_media_and_notify_once() {
        use std::sync::Arc;
        let server_dir = tempfile::tempdir().unwrap();
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let state = crate::server::Server::open(server_dir.path()).unwrap();
        let source = Arc::new(Store::open(a.path()).unwrap());
        let target = Arc::new(Store::open(b.path()).unwrap());
        let path = a.path().join("hello.txt");
        std::fs::write(&path, "Attached to a friend's post").unwrap();
        let media = source.blobs().import(&path).unwrap();
        let post = source
            .publish_with_attachments("Hello friends".into(), None, vec![media.clone()])
            .unwrap();
        let source_node = mdt_net::Node::start(source.clone(), true).await.unwrap();
        let target_node = mdt_net::Node::start(target.clone(), true).await.unwrap();
        let friend_did = "did:plc:abcdefghijklmnopqrstuvwx";
        let owner_did = "did:plc:zyxwvutsrqponmlkjihgfedc";
        // Inject the outcome of a verified PDS response; no test can self-register bindings over HTTP.
        let proof = mdt_social::proof::Proof::create(source.identity(), friend_did).unwrap();
        state
            .registry
            .bind_verified(&Binding {
                platform: "bluesky".into(),
                account: friend_did.into(),
                handle: "friend.test".into(),
                author: source.identity().public_key(),
                verified_at: now(),
                expires_at: now() + 86400,
                alias: None,
                proof: Some(proof),
            })
            .unwrap();
        state
            .registry
            .announce(
                &Announcement::create(
                    source.identity(),
                    source_node.ticket().unwrap(),
                    vec![post.id.clone()],
                    now(),
                )
                .unwrap(),
                now(),
            )
            .unwrap();
        let mut graph = Graph::open(target.root()).unwrap();
        let mut job = graph
            .start("bluesky", owner_did, "following", false)
            .unwrap();
        graph
            .apply(
                &mut job,
                &[mdt_social::graph::Person {
                    id: friend_did.into(),
                    handle: "friend.test".into(),
                    name: "Friend".into(),
                    legacy_alias: None,
                }],
                None,
            )
            .unwrap();
        let mut settings = mdt_social::service::Settings::default();
        settings.accounts.insert(
            "bluesky".into(),
            mdt_social::auth::Account {
                platform: "bluesky".into(),
                id: owner_did.into(),
                handle: "owner.test".into(),
                name: "Owner".into(),
                verified_at: now(),
                legacy_alias: None,
            },
        );
        std::fs::write(
            target.root().join("social.json"),
            serde_json::to_vec(&settings).unwrap(),
        )
        .unwrap();
        let social = Social::open(target.clone(), Arc::new(|_| {})).unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let app = crate::server::router(state.clone(), server_dir.path().join("web"));
        let task = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let discovery = Discovery::open(target.root()).unwrap();
        discovery
            .configure(Config {
                url,
                enabled: true,
                cache_posts: true,
                sync_connections: true,
                bluesky_fallback: true,
            })
            .unwrap();
        discovery.save("last_bluesky_link", &now()).unwrap();
        let progress = discovery
            .tick(&target, &social, &target_node, true)
            .await
            .unwrap();
        assert_eq!(progress.status, "connected", "{}", progress.detail);
        assert_eq!(progress.matched, 1);
        assert_eq!(progress.received, 1);
        assert_eq!(progress.media_received, 1);
        assert_eq!(target.follows().unwrap().len(), 1);
        assert_eq!(target.get(&post.id).unwrap().unwrap(), post);
        assert!(target.blobs().available(&media));
        assert!(discovery.snapshot().unwrap().matches[0].new);
        discovery.mark_seen().unwrap();
        drop(discovery);
        let discovery = Discovery::open(target.root()).unwrap();
        let progress = discovery
            .tick(&target, &social, &target_node, true)
            .await
            .unwrap();
        assert_eq!(progress.matched, 0);
        assert_eq!(progress.received, 0);
        assert!(!discovery.snapshot().unwrap().matches[0].new);
        // A reader's replica cannot authorize publishing the author's document to a web cache.
        assert!(state.registry.document(&post.id).is_err());
        source_node.close().await;
        target_node.close().await;
        task.abort();
    }
}
