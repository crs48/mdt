use super::*;
use crate::bluesky::{self, Atproto, Directory, Publication, Record};
use std::{
    collections::{BTreeMap, BTreeSet},
    time::Duration,
};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct BackupStatus {
    pub status: String,
    pub detail: String,
    pub expires_at: Option<u64>,
}
fn paused() -> BackupStatus {
    BackupStatus {
        status: "paused".into(),
        detail: "This device is not advertising while seeding is paused. Bluesky discovery remains available for reading.".into(),
        expires_at: None,
    }
}

impl Discovery {
    pub(super) async fn run(
        &self,
        store: &Store,
        social: &Social,
        node: &mdt_net::Node,
        local_only: bool,
        progress: &mut Progress,
    ) -> Result<()> {
        Box::pin(self.run_with_directory(
            store,
            social,
            node,
            local_only,
            progress,
            &Atproto { social },
        ))
        .await
    }
    pub(super) async fn run_with_directory(
        &self,
        store: &Store,
        social: &Social,
        node: &mdt_net::Node,
        local_only: bool,
        progress: &mut Progress,
        directory: &impl Directory,
    ) -> Result<()> {
        let config = &self.config()?;
        if config.bluesky_fallback && !local_only {
            match tokio::time::timeout(
                Duration::from_secs(12),
                Box::pin(self.publish_backup(store, social, node, directory)),
            )
            .await
            {
                Ok(Ok(status)) => progress.bluesky = status,
                result => {
                    let detail = match result {
                        Ok(Err(error)) => format!("{error:#}"),
                        _ => "Bluesky discovery publication timed out".into(),
                    };
                    progress.bluesky = BackupStatus {
                        status: "needs_attention".into(),
                        detail: format!(
                            "{detail}. Refresh Bluesky sign-in in Profile if discovery permission is missing; read-only fallback still works."
                        ),
                        expires_at: None,
                    };
                    self.save("bluesky_last_status", &progress.bluesky)?;
                }
            }
        } else {
            progress.bluesky.status = if local_only { "local_only" } else { "disabled" }.into();
        }
        let primary = tokio::time::timeout(
            Duration::from_secs(75),
            Box::pin(self.run_primary(store, social, node, local_only, config, progress)),
        )
        .await;
        match primary {
            Ok(Ok(())) => {
                progress.source = "tracker".into();
                Ok(())
            }
            result => {
                let error = match result {
                    Ok(Err(error)) => format!("{error:#}"),
                    _ => "Tracker timed out".into(),
                };
                progress.primary_error = Some(error.clone());
                if !config.bluesky_fallback {
                    anyhow::bail!("{error}");
                }
                progress.source = "bluesky".into();
                tokio::time::timeout(
                    Duration::from_secs(90),
                    Box::pin(self.run_fallback(store, social, node, config, progress, directory)),
                )
                .await
                .context(
                    "Bluesky fallback time limit reached; the next check resumes saved cursors",
                )?
            }
        }
    }
    async fn publish_backup(
        &self,
        store: &Store,
        social: &Social,
        node: &mdt_net::Node,
        directory: &impl Directory,
    ) -> Result<BackupStatus> {
        let settings = social.snapshot()?;
        if node.seeding_status().limits.connections == 0 {
            self.remove_backup_with(directory).await?;
            return Ok(paused());
        }
        let Some(account) = settings.settings.accounts.get("bluesky") else {
            return Ok(BackupStatus { status: "read_only".into(), detail: "Connect Bluesky to advertise this device. Public fallback discovery does not require sign-in.".into(), expires_at: None });
        };
        if settings.busy {
            return Ok(BackupStatus {
                status: "waiting".into(),
                detail: "Waiting for the current account operation.".into(),
                expires_at: None,
            });
        }
        let ticket = node.public_ticket().await?;
        // Recheck after waiting for the relay. Native seeding policy is authoritative.
        ensure!(
            node.seeding_status().limits.connections > 0,
            "Seeding paused before advertisement"
        );
        let result = self
            .publish_ticket(store, &account.id, ticket, directory)
            .await?;
        if node.seeding_status().limits.connections == 0 {
            self.remove_backup_with(directory).await?;
            return Ok(paused());
        }
        Ok(result)
    }
    async fn publish_ticket(
        &self,
        store: &Store,
        did: &str,
        ticket: String,
        directory: &impl Directory,
    ) -> Result<BackupStatus> {
        let published: Option<Publication> = self.setting("bluesky_publication")?;
        let confirmed: Option<(String, u64)> = self.setting("bluesky_confirmed")?;
        if let Some(previous) = &published
            && previous.did == did
            && previous.ticket == ticket
            && previous.expires_at > now() + 300
            && confirmed.as_ref() == Some(&(previous.rkey.clone(), previous.expires_at))
        {
            return Ok(BackupStatus {
                status: "published".into(),
                detail: "This device has a signed, expiring discovery record on Bluesky.".into(),
                expires_at: Some(previous.expires_at),
            });
        }
        let last_attempt: u64 = self.setting("bluesky_publish_attempt")?;
        if now().saturating_sub(last_attempt) < 300 {
            return self.setting("bluesky_last_status");
        }
        self.save("bluesky_publish_attempt", &now())?;
        self.save(
            "bluesky_last_status",
            &BackupStatus {
                status: "waiting".into(),
                detail: "Waiting to retry Bluesky publication.".into(),
                expires_at: published.as_ref().map(|p| p.expires_at),
            },
        )?;
        let record = Record::create(store.identity(), did, ticket, now())?;
        // Save cleanup intent before the remote write: cancellation or a lost response
        // must not leave an advertisement that opt-out cannot identify.
        let published = Publication {
            did: did.into(),
            rkey: record.rkey()?,
            expires_at: record.announcement.presence.expires_at,
            ticket: record.announcement.presence.ticket.clone(),
        };
        self.save("bluesky_publication", &Some(&published))?;
        directory.publish(&record).await?;
        self.save(
            "bluesky_confirmed",
            &Some((published.rkey.clone(), published.expires_at)),
        )?;
        let status = BackupStatus {
            status: "published".into(),
            detail: "This device has a signed, expiring discovery record on Bluesky.".into(),
            expires_at: Some(published.expires_at),
        };
        self.save("bluesky_last_status", &status)?;
        Ok(status)
    }
    async fn remove_backup_with(&self, directory: &impl Directory) -> Result<()> {
        let published: Option<Publication> = self.setting("bluesky_publication")?;
        if let Some(published) = published {
            // An expired advertisement is already unusable; no credential prompt is needed.
            if published.expires_at > now() {
                directory.remove(&published).await?;
            }
            self.save("bluesky_publication", &Option::<Publication>::None)?;
            self.save("bluesky_confirmed", &Option::<(String, u64)>::None)?;
            self.save("bluesky_publish_attempt", &0u64)?;
        }
        Ok(())
    }
    /// Settings are persisted before this best-effort cleanup; failure cannot re-enable sharing.
    pub async fn remove_backup(&self, social: &Social) -> Result<()> {
        tokio::time::timeout(Duration::from_secs(8), async {
            let _guard = self.busy.lock().await;
            let config = self.config()?;
            // A concurrent settings change may have re-enabled discovery while
            // this cleanup waited. Do not delete its freshly published record.
            if !config.enabled || !config.bluesky_fallback {
                self.remove_backup_with(&Atproto { social }).await?;
            }
            Ok(())
        })
        .await
        .context("Removing the Bluesky advertisement timed out; it will expire automatically")?
    }
    pub(super) fn remember_peer(&self, presence: &Announcement) -> Result<()> {
        presence.verify(now())?;
        let key = format!("bluesky_peer:{}", presence.presence.author);
        let previous: Vec<Announcement> = self.setting(&key)?;
        let mut peers = BTreeMap::new();
        for peer in previous
            .into_iter()
            .chain(std::iter::once(presence.clone()))
        {
            if peer.verify(now()).is_ok() {
                let endpoint = mdt_net::decode_ticket(&peer.presence.ticket)?
                    .address
                    .id
                    .to_string();
                if peers.get(&endpoint).is_none_or(|old: &Announcement| {
                    old.presence.issued_at <= peer.presence.issued_at
                }) {
                    peers.insert(endpoint, peer);
                }
            }
        }
        let mut peers = peers.into_values().collect::<Vec<_>>();
        peers.sort_by_key(|peer| std::cmp::Reverse(peer.presence.issued_at));
        peers.truncate(4);
        self.save(&key, &peers)
    }
    fn cached_peers(&self, author: &str) -> Result<Vec<Announcement>> {
        let peers: Vec<Announcement> = self.setting(&format!("bluesky_peer:{author}"))?;
        Ok(peers
            .into_iter()
            .filter(|peer| peer.presence.author == author && peer.verify(now()).is_ok())
            .take(4)
            .collect())
    }
    pub async fn lookup(&self, social: &Social, queries: Vec<AccountQuery>) -> Result<Vec<Match>> {
        ensure!(
            !queries.is_empty() && queries.len() <= 10,
            "Look up 1–10 public profiles"
        );
        for query in &queries {
            query.validate()?;
        }
        let config = self.config()?;
        ensure!(config.enabled, "Enable public discovery first");
        let primary = tokio::time::timeout(
            Duration::from_secs(5),
            self.client()?.lookup(queries.clone()),
        )
        .await;
        if let Ok(Ok(found)) = &primary
            && (!found.is_empty() || !config.bluesky_fallback)
        {
            return Ok(found.clone());
        }
        if !config.bluesky_fallback || queries.iter().any(|query| query.platform != "bluesky") {
            return primary.context("Tracker lookup timed out")?;
        }
        let directory = Atproto { social };
        let mut matches = Vec::new();
        for query in queries {
            matches.extend(
                tokio::time::timeout(Duration::from_secs(8), directory.lookup(&query.account))
                    .await
                    .context("Bluesky lookup timed out")??,
            );
        }
        Ok(matches)
    }
    async fn run_fallback(
        &self,
        store: &Store,
        social: &Social,
        node: &mdt_net::Node,
        config: &Config,
        progress: &mut Progress,
        directory: &impl Directory,
    ) -> Result<()> {
        let follows = store.follows()?;
        let mut candidates = BTreeMap::<String, bool>::new();
        // Existing verified bindings let a raw MDT-key follow recover without a handle lookup.
        let cursor: usize = self.setting("bluesky_follow_cursor")?;
        let cursor = if cursor >= follows.len() { 0 } else { cursor };
        for contact in follows.iter().skip(cursor).take(2) {
            if store.is_blocked(&contact.author)? {
                continue;
            }
            let raw: Option<String> = self
                .db()?
                .read()?
                .query_row(
                    "SELECT data FROM matches WHERE author=?",
                    [&contact.author],
                    |row| row.get(0),
                )
                .optional()?;
            if let Some(raw) = raw {
                let binding: Binding = serde_json::from_str(&raw)?;
                if binding.platform == "bluesky" {
                    candidates.insert(binding.account, false);
                }
            }
        }
        self.save(
            "bluesky_follow_cursor",
            &if cursor + 2 >= follows.len() {
                0
            } else {
                cursor + 2
            },
        )?;
        if let Some(account) = social.snapshot()?.settings.accounts.get("bluesky") {
            let key = format!("bluesky_graph:{}", account.id);
            let after: Option<String> = self.setting(&key)?;
            let page =
                Graph::open(store.root())?.page("bluesky", &account.id, after.as_deref(), 3)?;
            self.save(&key, &page.next)?;
            for edge in page.connections {
                candidates
                    .entry(edge.person.id)
                    .and_modify(|value| *value |= edge.following)
                    .or_insert(edge.following);
            }
        }
        let after: String = self.setting("bluesky_contact_cursor")?;
        let handles =
            mdt_social::contacts::Contacts::open(store.root())?.public_handles(&after, 1)?;
        if let Some((platform, handle)) = handles.first() {
            self.save("bluesky_contact_cursor", &format!("{platform}:{handle}"))?;
            if platform == "bluesky"
                && let Ok(Ok(identity)) = tokio::time::timeout(
                    Duration::from_secs(5),
                    social.http.bluesky_identity(handle),
                )
                .await
            {
                candidates.entry(identity.did).or_insert(false);
            }
        } else {
            self.save("bluesky_contact_cursor", &String::new())?;
        }
        let mut responded = false;
        let mut sync = BTreeMap::<String, Vec<Announcement>>::new();
        let mut bootstrap_authors = BTreeSet::new();
        for (did, following) in candidates {
            match tokio::time::timeout(Duration::from_secs(8), directory.lookup(&did)).await {
                Ok(Ok(found)) => {
                    responded = true;
                    for found in found {
                        self.accept_match(
                            store,
                            found.clone(),
                            following && config.sync_connections,
                            progress,
                        )?;
                        if let Some(presence) = found.presence {
                            sync.entry(found.binding.author).or_default().push(presence);
                        }
                    }
                }
                result => progress.warnings.push(match result {
                    Ok(Err(error)) => format!("Bluesky account {did}: {error:#}"),
                    _ => format!("Bluesky account {did} timed out"),
                }),
            }
        }
        // Cached tickets remain usable only within their original signed validity interval.
        for contact in follows.iter().skip(cursor).take(2) {
            let peers = self.cached_peers(&contact.author)?;
            if !peers.is_empty() {
                responded = true;
                sync.entry(contact.author.clone())
                    .or_default()
                    .extend(peers);
            }
        }
        // Bootstrap is deliberately tiny and never auto-follows a stranger.
        if follows.is_empty() && sync.is_empty() {
            let last: u64 = self.setting("bluesky_bootstrap_at")?;
            if now().saturating_sub(last) >= 300 {
                self.save("bluesky_bootstrap_at", &now())?;
                let index: usize = self.setting("bluesky_relay_index")?;
                self.save(
                    "bluesky_relay_index",
                    &((index + 1) % bluesky::DEFAULT_RELAYS.len()),
                )?;
                let relay = bluesky::DEFAULT_RELAYS[index % bluesky::DEFAULT_RELAYS.len()];
                let key = format!("bluesky_relay_cursor:{relay}");
                let after: Option<String> = self.setting(&key)?;
                let page = bluesky::bootstrap_with(directory, relay, after.as_deref(), 2).await?;
                self.save(&key, &page.next)?;
                responded = true;
                progress.warnings.extend(page.warnings);
                for found in page.peers {
                    if found.binding.author == store.identity().public_key()
                        || store.is_blocked(&found.binding.author)?
                    {
                        continue;
                    }
                    if let Some(presence) = found.presence {
                        self.remember_peer(&presence)?;
                        bootstrap_authors.insert(found.binding.author.clone());
                        sync.entry(found.binding.author).or_default().push(presence);
                    }
                }
                self.save("bluesky_bootstrap_ok", &now())?;
            } else {
                responded |= now().saturating_sub(self.setting("bluesky_bootstrap_ok")?) < 300;
            }
        }
        ensure!(
            responded,
            "No verified cached peers or reachable Bluesky directory; discovery will retry"
        );
        if config.sync_connections {
            let current_follows = store.follows()?;
            let mut attempts = 0;
            let mut endpoints = BTreeSet::new();
            for (author, peers) in sync {
                if store.is_blocked(&author)? || author == store.identity().public_key() {
                    continue;
                }
                // A follower or contact is a match, not permission to auto-follow/download them.
                if !bootstrap_authors.contains(&author)
                    && !current_follows
                        .iter()
                        .any(|contact| contact.author == author)
                {
                    continue;
                }
                // Multiple announcements can point to the same author. Count
                // a failure only if none of the attempted endpoints worked.
                let mut failed = false;
                for presence in peers {
                    if presence.verify(now()).is_err() {
                        continue;
                    }
                    let endpoint = mdt_net::decode_ticket(&presence.presence.ticket)?
                        .address
                        .id;
                    if !endpoints.insert(endpoint) {
                        continue;
                    }
                    if attempts >= 3 {
                        break;
                    }
                    attempts += 1;
                    if let Ok(Ok(result)) = tokio::time::timeout(
                        Duration::from_secs(10),
                        node.sync(&presence.presence.ticket),
                    )
                    .await
                    {
                        self.record_download(progress, result)?;
                        failed = false;
                        break;
                    }
                    failed = true;
                }
                if failed {
                    progress.sync_pending += 1;
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bluesky::{Repo, RepoPage};
    use std::sync::{Arc, Mutex};
    const FRIEND: &str = "did:plc:abcdefghijklmnopqrstuvwx";
    const OWNER: &str = "did:plc:bbbbbbbbbbbbbbbbbbbbbbbb";
    #[derive(Default)]
    struct FakeDirectory {
        found: Vec<Match>,
        fail: bool,
        writes: Mutex<Vec<String>>,
        reads: Mutex<Vec<String>>,
        pages: Mutex<Vec<(Option<String>, usize)>>,
    }
    impl Directory for FakeDirectory {
        async fn lookup(&self, did: &str) -> Result<Vec<Match>> {
            self.reads.lock().unwrap().push(did.into());
            ensure!(!self.fail, "PDS unavailable");
            Ok(self
                .found
                .iter()
                .filter(|found| found.binding.account == did)
                .cloned()
                .collect())
        }
        async fn publish(&self, record: &Record) -> Result<()> {
            self.writes.lock().unwrap().push(record.rkey()?);
            ensure!(!self.fail, "PDS write response lost");
            Ok(())
        }
        async fn remove(&self, published: &Publication) -> Result<()> {
            self.writes
                .lock()
                .unwrap()
                .push(format!("delete:{}", published.rkey));
            Ok(())
        }
        async fn repos(&self, _: &str, cursor: Option<&str>, limit: usize) -> Result<RepoPage> {
            ensure!(!self.fail, "Relay unavailable");
            self.pages
                .lock()
                .unwrap()
                .push((cursor.map(String::from), limit));
            Ok(RepoPage {
                repos: vec![Repo { did: FRIEND.into() }],
                cursor: Some("next-page".into()),
            })
        }
    }
    fn social(store: Arc<Store>, imported_friend: bool) -> Social {
        if imported_friend {
            let mut settings = mdt_social::service::Settings::default();
            settings.accounts.insert(
                "bluesky".into(),
                mdt_social::auth::Account {
                    platform: "bluesky".into(),
                    id: OWNER.into(),
                    handle: "owner.example.com".into(),
                    name: "Owner".into(),
                    verified_at: now(),
                    legacy_alias: None,
                },
            );
            mdt_core::settings::save(store.root(), "social", &settings).unwrap();
            let mut graph = Graph::open(store.root()).unwrap();
            let mut job = graph.start("bluesky", OWNER, "following", false).unwrap();
            graph
                .apply(
                    &mut job,
                    &[mdt_social::graph::Person {
                        id: FRIEND.into(),
                        handle: "friend.example.com".into(),
                        name: "Friend".into(),
                        legacy_alias: None,
                    }],
                    None,
                )
                .unwrap();
        }
        Social::open(store, Arc::new(|_| {})).unwrap()
    }
    fn found(store: &Store, ticket: String) -> Match {
        let proof = mdt_social::proof::Proof::create(store.identity(), FRIEND).unwrap();
        Match {
            binding: Binding {
                platform: "bluesky".into(),
                account: FRIEND.into(),
                handle: "friend.example.com".into(),
                author: store.identity().public_key(),
                verified_at: now(),
                expires_at: now() + 86400,
                alias: None,
                proof: Some(proof),
            },
            presence: Some(Announcement::create(store.identity(), ticket, vec![], now()).unwrap()),
        }
    }
    fn setup(root: &Path, sync: bool) -> Discovery {
        let discovery = Discovery::open(root).unwrap();
        discovery
            .configure(Config {
                url: "http://127.0.0.1:1".into(),
                enabled: true,
                cache_posts: false,
                sync_connections: sync,
                bluesky_fallback: true,
            })
            .unwrap();
        discovery
    }
    fn public_ticket(store: &Store) -> String {
        mdt_net::encode_ticket(
            store.identity(),
            mdt_net::PeerInfo {
                address: iroh::EndpointAddr::new(iroh::SecretKey::from_bytes(&[7; 32]).public())
                    .with_relay_url("https://relay.example.com".parse().unwrap()),
                author: store.identity().public_key(),
                name: "Publication test".into(),
                epoch: "1".repeat(32),
            },
        )
        .unwrap()
    }
    #[tokio::test]
    async fn publication_is_throttled_renewed_and_remembers_uncertain_writes_for_cleanup() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let discovery = setup(root.path(), true);
        let directory = FakeDirectory::default();
        let ticket = public_ticket(&store);
        for _ in 0..2 {
            let status = discovery
                .publish_ticket(&store, OWNER, ticket.clone(), &directory)
                .await
                .unwrap();
            assert_eq!(status.status, "published");
        }
        assert_eq!(directory.writes.lock().unwrap().len(), 1);
        let mut previous: Publication = discovery
            .setting::<Option<Publication>>("bluesky_publication")
            .unwrap()
            .unwrap();
        previous.expires_at = now() + 200;
        discovery
            .save("bluesky_publication", &Some(previous))
            .unwrap();
        discovery
            .save("bluesky_publish_attempt", &(now() - 301))
            .unwrap();
        discovery
            .publish_ticket(&store, OWNER, ticket.clone(), &directory)
            .await
            .unwrap();
        let writes = directory.writes.lock().unwrap().clone();
        assert_eq!(writes.len(), 2);
        assert_eq!(writes[0], writes[1]); // Renewal replaces the same device record.
        discovery.remove_backup_with(&directory).await.unwrap();
        assert!(
            discovery
                .setting::<Option<Publication>>("bluesky_publication")
                .unwrap()
                .is_none()
        );

        let failing = FakeDirectory {
            fail: true,
            ..Default::default()
        };
        assert!(
            discovery
                .publish_ticket(&store, OWNER, ticket.clone(), &failing)
                .await
                .is_err()
        );
        assert!(
            discovery
                .setting::<Option<Publication>>("bluesky_publication")
                .unwrap()
                .is_some()
        );
        assert!(
            discovery
                .setting::<Option<(String, u64)>>("bluesky_confirmed")
                .unwrap()
                .is_none()
        );
        assert_eq!(
            discovery
                .publish_ticket(&store, OWNER, ticket, &failing)
                .await
                .unwrap()
                .status,
            "waiting"
        );
        assert_eq!(failing.writes.lock().unwrap().len(), 1);
        discovery.remove_backup_with(&failing).await.unwrap();
        assert!(failing.writes.lock().unwrap()[1].starts_with("delete:"));
    }
    #[tokio::test]
    async fn tracker_outage_discovers_signed_friend_and_syncs_real_peer_media() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let source = Arc::new(Store::open(a.path()).unwrap());
        let target = Arc::new(Store::open(b.path()).unwrap());
        let file = a.path().join("hello.txt");
        std::fs::write(&file, b"Peer data survives a tracker outage").unwrap();
        let media = source.blobs().import(&file).unwrap();
        let post = source
            .publish_with_attachments("Tracker-free post".into(), None, vec![media.clone()])
            .unwrap();
        let source_node = mdt_net::Node::start(source.clone(), true).await.unwrap();
        let target_node = mdt_net::Node::start(target.clone(), true).await.unwrap();
        // Substitute only the verified PDS boundary. Actual signed peer transfer runs over QUIC.
        let directory = FakeDirectory {
            found: vec![found(&source, source_node.ticket().unwrap())],
            ..Default::default()
        };
        let social = social(target.clone(), true);
        let discovery = setup(target.root(), true);
        let mut progress = Progress::default();
        discovery
            .run_with_directory(
                &target,
                &social,
                &target_node,
                true,
                &mut progress,
                &directory,
            )
            .await
            .unwrap();
        assert_eq!(progress.source, "bluesky");
        assert!(progress.primary_error.is_some());
        assert_eq!(progress.matched, 1);
        assert_eq!(progress.received, 1);
        assert_eq!(progress.media_received, 1);
        assert_eq!(progress.sync_pending, 0);
        assert_eq!(target.get(&post.id).unwrap().unwrap(), post);
        assert!(target.blobs().available(&media));
        assert_eq!(
            target.follows().unwrap()[0].author,
            source.identity().public_key()
        );
        assert!(directory.writes.lock().unwrap().is_empty());
        // A rebuild preserves fallback bindings/tickets, but cannot extend signed expiry.
        discovery.rebuild().unwrap();
        assert_eq!(discovery.snapshot().unwrap().matches.len(), 1);
        assert_eq!(
            discovery
                .cached_peers(&source.identity().public_key())
                .unwrap()
                .len(),
            1
        );
        // A later PDS outage can still use a previously verified, unexpired ticket.
        let unavailable = FakeDirectory {
            fail: true,
            ..Default::default()
        };
        discovery
            .run_with_directory(
                &target,
                &social,
                &target_node,
                true,
                &mut Progress::default(),
                &unavailable,
            )
            .await
            .unwrap();
        // Fresh and cached copies of the same ticket count as one failure.
        source_node
            .configure_seeding(mdt_net::seeding::Config {
                mode: mdt_net::seeding::Mode::Off,
                ..Default::default()
            })
            .await
            .unwrap();
        let mut refused = Progress::default();
        discovery
            .run_with_directory(
                &target,
                &social,
                &target_node,
                true,
                &mut refused,
                &directory,
            )
            .await
            .unwrap();
        assert_eq!(refused.sync_pending, 1);
        let mut expired = directory.found[0].presence.clone().unwrap();
        expired.presence.expires_at = now() - 1;
        discovery
            .save(
                &format!("bluesky_peer:{}", source.identity().public_key()),
                &vec![expired],
            )
            .unwrap();
        assert!(
            discovery
                .cached_peers(&source.identity().public_key())
                .unwrap()
                .is_empty()
        );
        source_node.close().await;
        target_node.close().await;
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn production_fallback_phases_fit_a_tokio_worker_stack() {
        let root = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::open(root.path()).unwrap());
        let node = mdt_net::Node::start(store.clone(), true).await.unwrap();
        let social = social(store.clone(), false);
        let discovery = setup(store.root(), true);
        // A recently checked empty bootstrap page avoids external services. Unlike
        // FakeDirectory, tick instantiates the production OAuth/PDS futures.
        discovery.save("bluesky_bootstrap_at", &now()).unwrap();
        discovery.save("bluesky_bootstrap_ok", &now()).unwrap();
        tokio::spawn(async move {
            let progress = discovery.tick(&store, &social, &node, false).await.unwrap();
            assert_eq!(progress.status, "fallback", "{}", progress.detail);
            assert_eq!(progress.bluesky.status, "read_only");
            assert!(progress.primary_error.is_some());
            node.close().await;
        })
        .await
        .unwrap();
    }
    #[tokio::test]
    async fn disabling_connection_sync_keeps_matches_without_following_or_downloading() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let source = Arc::new(Store::open(a.path()).unwrap());
        let target = Arc::new(Store::open(b.path()).unwrap());
        let post = source
            .publish("Do not download without sync enabled".into(), None)
            .unwrap();
        let source_node = mdt_net::Node::start(source.clone(), true).await.unwrap();
        let node = mdt_net::Node::start(target.clone(), true).await.unwrap();
        let directory = FakeDirectory {
            found: vec![found(&source, source_node.ticket().unwrap())],
            ..Default::default()
        };
        let discovery = setup(target.root(), false);
        let social = social(target.clone(), true);
        let mut progress = Progress::default();
        discovery
            .run_with_directory(&target, &social, &node, true, &mut progress, &directory)
            .await
            .unwrap();
        assert_eq!(progress.matched, 1);
        assert_eq!(progress.received, 0);
        assert!(target.follows().unwrap().is_empty());
        assert!(target.get(&post.id).unwrap().is_none());
        source_node.close().await;
        node.close().await;
    }
    #[tokio::test]
    async fn bootstrap_is_bounded_throttled_and_never_auto_follows_strangers() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let source = Arc::new(Store::open(a.path()).unwrap());
        let target = Arc::new(Store::open(b.path()).unwrap());
        let source_node = mdt_net::Node::start(source.clone(), true).await.unwrap();
        let node = mdt_net::Node::start(target.clone(), true).await.unwrap();
        let directory = FakeDirectory {
            found: vec![found(&source, source_node.ticket().unwrap())],
            ..Default::default()
        };
        let social = social(target.clone(), false);
        let discovery = setup(target.root(), true);
        for _ in 0..2 {
            discovery
                .run_with_directory(
                    &target,
                    &social,
                    &node,
                    true,
                    &mut Progress::default(),
                    &directory,
                )
                .await
                .unwrap();
        }
        assert_eq!(directory.pages.lock().unwrap().len(), 1);
        assert_eq!(directory.pages.lock().unwrap()[0].1, 2);
        assert!(target.follows().unwrap().is_empty());
        assert!(discovery.snapshot().unwrap().matches.is_empty());
        source_node.close().await;
        node.close().await;
    }
    #[tokio::test]
    async fn seeding_pause_removes_own_advertisement_and_disabled_fallback_makes_no_reads() {
        let root = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::open(root.path()).unwrap());
        let node = mdt_net::Node::start(store.clone(), true).await.unwrap();
        node.configure_seeding(mdt_net::seeding::Config {
            mode: mdt_net::seeding::Mode::Off,
            ..Default::default()
        })
        .await
        .unwrap();
        let social = social(store.clone(), true);
        let discovery = setup(store.root(), true);
        let directory = FakeDirectory::default();
        discovery
            .save(
                "bluesky_publication",
                &Some(Publication {
                    did: OWNER.into(),
                    rkey: "own-device".into(),
                    expires_at: now() + 900,
                    ticket: "fixture".into(),
                }),
            )
            .unwrap();
        let status = discovery
            .publish_backup(&store, &social, &node, &directory)
            .await
            .unwrap();
        assert_eq!(status.status, "paused");
        assert_eq!(&*directory.writes.lock().unwrap(), &["delete:own-device"]);
        let mut config = discovery.config().unwrap();
        config.bluesky_fallback = false;
        discovery.configure(config).unwrap();
        let result = discovery
            .run_with_directory(
                &store,
                &social,
                &node,
                true,
                &mut Progress::default(),
                &directory,
            )
            .await;
        assert!(result.is_err());
        assert!(directory.reads.lock().unwrap().is_empty());
        assert!(directory.pages.lock().unwrap().is_empty());
        node.close().await;
    }
    #[test]
    fn old_config_enables_fallback_and_tracker_change_keeps_cleanup_state() {
        let config: Config = serde_json::from_value(serde_json::json!({"url":"https://mdt.sh","enabled":true,"cache_posts":false,"sync_connections":false})).unwrap();
        assert!(config.bluesky_fallback);
        let root = tempfile::tempdir().unwrap();
        let discovery = setup(root.path(), false);
        discovery
            .save(
                "bluesky_publication",
                &Some(Publication {
                    did: OWNER.into(),
                    rkey: "own-device".into(),
                    expires_at: now() + 900,
                    ticket: "fixture".into(),
                }),
            )
            .unwrap();
        discovery.configure(config).unwrap();
        assert!(
            discovery
                .setting::<Option<Publication>>("bluesky_publication")
                .unwrap()
                .is_some()
        );
    }
    #[test]
    fn apex_tracker_migration_preserves_consent_and_custom_hosts() {
        let root = tempfile::tempdir().unwrap();
        let discovery = Discovery::open(root.path()).unwrap();
        let mut config = discovery.config().unwrap();
        config.url = "https://mdt.sh/".into();
        config.enabled = false;
        config.bluesky_fallback = false;
        discovery.save("config", &config).unwrap();
        discovery.save("matched_fixture", &42u64).unwrap();
        drop(discovery);
        let migrated = Discovery::open(root.path()).unwrap();
        assert_eq!(migrated.config().unwrap().url, "https://tracker.mdt.sh");
        assert!(!migrated.config().unwrap().enabled);
        assert!(!migrated.config().unwrap().bluesky_fallback);
        assert_eq!(migrated.setting::<u64>("matched_fixture").unwrap(), 42);
        let mut custom = migrated.config().unwrap();
        custom.url = "https://community.example.com".into();
        migrated.configure(custom).unwrap();
        drop(migrated);
        assert_eq!(
            Discovery::open(root.path()).unwrap().config().unwrap().url,
            "https://community.example.com"
        );
    }
}
