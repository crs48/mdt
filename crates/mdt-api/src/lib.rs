//! Authenticated, loopback-only agent bridge. No HTTP or browser-accessible endpoint.
use anyhow::{Context, Result, ensure};
use mdt_core::{
    Store,
    catalog::{Catalog, Query},
    document::{POST_FORMAT, WITHDRAWAL_FORMAT},
};
use mdt_net::Node;
use mdt_social::Social;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    io::Write,
    net::{Ipv4Addr, SocketAddr},
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::{Mutex, Semaphore},
    task::{JoinHandle, JoinSet},
};
pub mod agent;
mod agent_search;
mod circle_identity;
pub use circle_identity::CircleIdentity;
mod discovery_schedule;
mod files;
pub mod invite_requests;
pub mod onboarding;
pub mod website;
mod witness;

#[derive(Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "method", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    /// Trusted local review surface. Agent tools cannot list or decide proposals.
    AgentPending,
    AgentDecide {
        id: String,
        approve: bool,
    },
    Status,
    BlueskyInvite {
        handle: String,
        did: Option<String>,
    },
    BlueskyInviteCompose {
        id: String,
    },
    BlueskyInviteCheck {
        id: String,
    },
    BlueskyInviteAccept {
        link: String,
        id: Option<String>,
        #[serde(default)]
        poll: bool,
    },
    InviteRequest {
        operation: invite_requests::Action,
    },
    CommunityStatus,
    CommunityFound,
    CommunityInvite {
        recipient: String,
    },
    CommunityAccept {
        invitation: String,
        root: String,
    },
    OnboardingStatus,
    OnboardingComplete {
        provider: Option<onboarding::Provider>,
        join_network: bool,
        import_history: bool,
    },
    OnboardingRetry,
    LibraryInfo,
    ImportCollection {
        path: PathBuf,
    },
    ExportCollection {
        path: PathBuf,
        #[serde(default)]
        flat: bool,
        #[serde(default)]
        include_private: bool,
    },
    OrganizeLibrary,
    CompactProofs,
    History {
        id: String,
        #[serde(default)]
        include_private: bool,
        after: Option<String>,
    },
    ReadVersion {
        id: String,
        #[serde(default)]
        include_private: bool,
    },
    Revise {
        interaction: Option<mdt_core::questions::Interaction>,
        parents: Vec<String>,
        /// Optionally submit the public revision to this pinned community after saving.
        witness_policy: Option<PathBuf>,
        body: String,
        #[serde(default)]
        attachments: Vec<PathBuf>,
        #[serde(default = "yes")]
        keep_media: bool,
        idempotency_key: Option<String>,
    },
    /// Suppress a whole post and its revisions; retain local content and media.
    Withdraw {
        id: String,
        #[serde(default)]
        reason: String,
    },
    IndexRebuild,
    FilePath {
        id: String,
    },
    DraftNew {
        path: Option<PathBuf>,
    },
    DraftEdit {
        id: String,
        path: Option<PathBuf>,
    },
    ValidateDraft {
        path: PathBuf,
    },
    PublishFile {
        path: PathBuf,
        /// Absolute path to a JSON witness policy for this publication only.
        witness_policy: Option<PathBuf>,
        idempotency_key: Option<String>,
        #[serde(default = "yes")]
        resolve_mentions: bool,
        #[serde(default)]
        destinations: Vec<String>,
    },
    IngestFile {
        path: PathBuf,
    },
    ExportFile {
        id: String,
        path: PathBuf,
    },
    WatchOutbox {
        account: String,
        #[serde(default)]
        destinations: Vec<String>,
    },
    NetworkStatus,
    /// Return bounded agent excerpts rather than full signed documents over the local bridge.
    AgentNetworkSearch {
        text: String,
        author: Option<String>,
        cursor: Option<String>,
        limit: Option<usize>,
    },
    NetworkQuery {
        text: String,
        author: Option<String>,
        cursor: Option<String>,
        limit: Option<usize>,
    },
    Fetch {
        id: String,
    },
    /// Inspect an origin's advertised witness key without pinning it.
    WitnessInfo {
        origin: String,
    },
    /// Submit a public post to the community pinned by an absolute policy path.
    WitnessSubmit {
        id: String,
        policy: PathBuf,
    },
    /// Check receipts and optionally export a new JSON file. Paths must be absolute.
    WitnessCheck {
        id: String,
        policy: PathBuf,
        #[serde(default)]
        offline: bool,
        export: Option<PathBuf>,
        /// Inclusive observation deadline in Unix seconds.
        by: Option<u64>,
    },
    /// Verify an exported proof offline against a local post and pinned policy.
    WitnessVerify {
        id: String,
        policy: PathBuf,
        proof: PathBuf,
        /// Inclusive observation deadline in Unix seconds.
        by: Option<u64>,
    },
    TrackerConfigure {
        url: String,
        enabled: bool,
        #[serde(default = "yes")]
        cache_posts: bool,
        #[serde(default = "yes")]
        sync_connections: bool,
        #[serde(default = "yes")]
        bluesky_fallback: bool,
    },
    /// Read a bounded, verified page of public Bluesky bootstrap peers.
    BlueskyPeers {
        relay: Option<String>,
        cursor: Option<String>,
        limit: Option<usize>,
    },
    Discover,
    NetworkSeen,
    Lookup {
        platform: String,
        account: String,
    },
    Outbox,
    Deliver {
        id: String,
        platform: String,
        #[serde(default)]
        retry_uncertain: bool,
    },
    /// Connect a public publication feed. This is not verified Substack account login.
    SubstackConnect {
        url: String,
        #[serde(default = "yes")]
        import_history: bool,
    },
    /// Import recent public feed entries or a full author export ZIP, locally only.
    SubstackImport {
        archive: Option<PathBuf>,
        publication: Option<String>,
    },
    SubstackDisconnect,
    ContactsStatus,
    ImportContacts {
        vcard: String,
    },
    ImportConnections {
        platform: String,
        #[serde(default)]
        restart: bool,
    },
    Circles,
    /// Verify the signed-in account. Only publish=true may create a public identity record.
    VerifyCircleIdentity {
        #[serde(default)]
        publish: bool,
    },
    SyncCircles,
    ChooseCircle {
        owner: String,
        id: String,
        active: bool,
    },
    CopyCircleMembers {
        id: String,
        source_owner: String,
        source_id: String,
    },
    SaveCircle {
        id: Option<String>,
        label: String,
    },
    CircleMembers {
        id: String,
    },
    CircleInvitation {
        #[serde(default)]
        name: String,
        id: String,
        recipient: String,
        active: bool,
    },
    AcceptCircle {
        ticket: String,
    },
    UnsubscribeCircle {
        owner: String,
        id: String,
    },
    /// Signed public post. Publishing makes it available to peers; it is not a delivery receipt.
    Post {
        body: String,
        /// Absolute path to a JSON witness policy for this publication only.
        witness_policy: Option<PathBuf>,
        #[serde(default)]
        circle_id: Option<String>,
        #[serde(default)]
        reply_to: Option<String>,
        #[serde(default)]
        attachments: Vec<PathBuf>,
        #[serde(default)]
        idempotency_key: Option<String>,
        #[serde(default = "yes")]
        resolve_mentions: bool,
        #[serde(default)]
        destinations: Vec<String>,
    },
    Share {
        id: String,
    },
    Follow {
        author: String,
        name: String,
        enabled: bool,
    },
    /// Inspect or configure serving budgets. Mode: auto/off/light/full.
    Seeding {
        mode: Option<String>,
        network: Option<String>,
    },
    Ticket,
    Sync {
        ticket: String,
        #[serde(default)]
        author: Option<String>,
    },
}
fn yes() -> bool {
    true
}

pub fn schema() -> Value {
    json!({"schema_version":1,"request":schemars::schema_for!(Request),"limits":{"header_bytes":mdt_core::document::MAX_HEADER,"body_bytes":mdt_core::document::MAX_BODY,"file_bytes":mdt_core::document::MAX_FILE,"wire_bytes":mdt_core::document::MAX_FILE,"header_depth":mdt_core::document::MAX_DEPTH,"header_fields":mdt_core::document::MAX_FIELDS,"header_collection_entries":mdt_core::document::MAX_COLLECTION,"attachments":mdt_core::document::MAX_ATTACHMENTS,"attachment_bytes":52428800,"idempotency_key_bytes":128},"response":{"schema_version":1,"ok":true,"data":{}},"error":{"schema_version":1,"ok":false,"error":{"code":"operation_failed","message":"Description","retryable":false}},"network":"Posts become available locally. Run serve, or leave the desktop app open, for peers to download them. sync pulls the ticket author's public posts and media; set author explicitly to retrieve that author's feed from a replica. seeding configures local upload budgets. network_query searches the configured tracker cache; fetch tries peers, then the cache, and verifies signatures and media. The tracker indexes participating users, not the entire internet."})
}
pub fn success(data: Value) -> Value {
    json!({"schema_version":1,"ok":true,"data":data})
}
pub fn failure(code: &str, message: &str, retryable: bool) -> Value {
    json!({"schema_version":1,"ok":false,"error":{"code":code,"message":message,"retryable":retryable}})
}
pub fn error(error: &anyhow::Error) -> Value {
    let message = format!("{error:#}");
    let (code, retryable) = if message.contains("Idempotency key already") {
        ("idempotency_conflict", false)
    } else if message.contains("already running") || message.contains("operation would block") {
        ("busy", true)
    } else if message.contains("already open") {
        ("profile_busy", true)
    } else if message.contains("not found") || message.contains("Unknown post") {
        ("not_found", false)
    } else if message.contains("timed out") {
        ("timeout", true)
    } else {
        ("operation_failed", false)
    };
    failure(code, &message, retryable)
}

pub struct Host {
    pub store: Arc<Store>,
    pub social: Arc<Social>,
    pub node: Mutex<Option<Arc<Node>>>,
    pub discovery: Arc<mdt_tracker::local::Discovery>,
    discovery_run: Mutex<Option<mdt_tracker::local::Progress>>,
    pub device: Arc<mdt_net::device::DeviceMonitor>,
    local_only: bool,
    circle_sync: Mutex<()>,
    circle_bindings: circle_identity::Bindings,
    onboarding: Mutex<()>,
    circle_wake: Arc<tokio::sync::Notify>,
    network_wake: Arc<tokio::sync::Notify>,
    import_wake: Arc<tokio::sync::Notify>,
}
pub struct PublishInput {
    pub feedback: Option<mdt_core::FeedbackMetadata>,
    pub ai: Vec<mdt_core::AiCredit>,
    pub circle_id: Option<String>,
    pub body: String,
    pub reply_to: Option<String>,
    pub attachments: Vec<mdt_core::Attachment>,
    pub idempotency_key: Option<String>,
    pub resolve_mentions: bool,
    pub destinations: Vec<String>,
}
impl Host {
    pub fn new(store: Arc<Store>, social: Arc<Social>, local_only: bool) -> Result<Self> {
        Self::with_device(
            store,
            social,
            local_only,
            Arc::new(mdt_net::device::DeviceMonitor::default()),
        )
    }
    pub fn with_device(
        store: Arc<Store>,
        social: Arc<Social>,
        local_only: bool,
        device: Arc<mdt_net::device::DeviceMonitor>,
    ) -> Result<Self> {
        let discovery = Arc::new(mdt_tracker::local::Discovery::open(store.root())?);
        Ok(Self {
            store,
            social,
            node: Mutex::new(None),
            local_only,
            discovery,
            discovery_run: Mutex::new(None),
            device,
            circle_sync: Mutex::new(()),
            circle_bindings: Default::default(),
            onboarding: Mutex::new(()),
            circle_wake: Arc::new(tokio::sync::Notify::new()),
            network_wake: Arc::new(tokio::sync::Notify::new()),
            import_wake: Arc::new(tokio::sync::Notify::new()),
        })
    }
    /// Circle updates and connection invitations share one encrypted mailbox.
    pub fn mail_sync_enabled(&self) -> Result<bool> {
        match self.store.setting("circle-sync")?.as_deref() {
            Some("on") => Ok(true),
            Some("off") => Ok(false),
            _ => Ok(self.discovery.config()?.enabled),
        }
    }

    pub async fn sync_circles(&self) -> Result<()> {
        use mdt_core::circle_mail::{PAGE, ReadInbox};
        let _guard = self.circle_sync.lock().await;
        let config = self.discovery.config()?;
        let client = mdt_tracker::client::Client::new(&config.url)?;
        ensure!(
            !self.local_only || client.is_loopback(),
            "Local-only profiles require a loopback circle relay"
        );
        let key = format!(
            "circle-cursor-{}-{}",
            self.store.identity().public_key(),
            hex::encode(Sha256::digest(config.url.as_bytes()))
        );
        let mut cursor = self
            .store
            .setting(&key)?
            .map(|s| s.parse())
            .transpose()?
            .unwrap_or(0);
        // Read even when publication admission is at capacity.
        for _ in 0..8 {
            let page = client
                .read_mail(&ReadInbox::new(self.store.identity(), cursor)?)
                .await?;
            let count = page.len();
            for item in page {
                self.store.receive_circle_mail(&item, &key)?;
                cursor = item.cursor;
            }
            if count < PAGE {
                break;
            }
        }
        // Queued shares can expire, change or be cancelled during a previous
        // upload. Never hold the rest of the queue across the network await.
        for _ in 0..8 * PAGE {
            let Some(mail) = self.store.next_circle_mail()? else {
                break;
            };
            client.put_mail(&mail).await?;
            self.store.sent_circle_mail(&mail)?;
        }
        Ok(())
    }
    pub async fn node(&self) -> Result<Arc<Node>> {
        let mut node = self.node.lock().await;
        if let Some(node) = node.as_ref() {
            return Ok(node.clone());
        }
        // Keep transport startup out of every caller's future, even when the
        // node is already running. Reviewed sync adds several nested awaits.
        let started = Arc::new(
            Box::pin(Node::start_with_device(
                self.store.clone(),
                self.local_only,
                self.device.clone(),
            ))
            .await?,
        );
        *node = Some(started.clone());
        Ok(started)
    }
    pub async fn call(&self, request: Request) -> Result<Value> {
        // Keep the largest request future off callers' stacks, including workflows
        // that perform several sequential operations on the same runtime thread.
        Box::pin(self.dispatch(request)).await
    }

    /// Saving tracker settings wakes the worker just as the desktop asks to
    /// find people. Join an overlapping check, but always start a fresh one if
    /// the previous check had already finished when this request arrived.
    async fn discover(&self) -> Result<mdt_tracker::local::Progress> {
        let mut completed = match self.discovery_run.try_lock() {
            Ok(guard) => guard,
            Err(_) => {
                let guard = self.discovery_run.lock().await;
                if let Some(progress) = &*guard {
                    return Ok(progress.clone());
                }
                // The earlier check was cancelled or failed before completion.
                guard
            }
        };
        *completed = None;
        let node = self.node().await?;
        let progress = self
            .discovery
            .tick(&self.store, &self.social, &node, self.local_only)
            .await?;
        *completed = Some(progress.clone());
        Ok(progress)
    }

    async fn dispatch(&self, request: Request) -> Result<Value> {
        match request {
            Request::InviteRequest { operation } => self.invite_request(operation).await,
            Request::BlueskyInvite { handle, did } => {
                self.social.bluesky_invite(&handle, did.as_deref()).await
            }
            Request::BlueskyInviteCompose { id } => {
                self.social.compose_bluesky_invite(&id)?;
                Ok(Value::Null)
            }
            Request::BlueskyInviteCheck { id } => {
                Ok(json!({"delivered": self.social.check_bluesky_invite(&id).await?}))
            }
            Request::BlueskyInviteAccept { link, id, poll } => {
                self.social
                    .claim_bluesky_invite(&link, id.as_deref(), poll)
                    .await
            }
            Request::CommunityStatus
            | Request::CommunityFound
            | Request::CommunityInvite { .. }
            | Request::CommunityAccept { .. } => {
                let store = self.store.clone();
                tokio::task::spawn_blocking(move || -> Result<Value> {
                    match request {
                        Request::CommunityFound => store.community_found()?,
                        Request::CommunityInvite { recipient } => {
                            return Ok(
                                json!({"invitation":store.community_invite(recipient.trim())?}),
                            );
                        }
                        Request::CommunityAccept { invitation, root } => {
                            store.community_accept(&invitation, &root)?
                        }
                        Request::CommunityStatus => (),
                        _ => unreachable!(),
                    }
                    Ok(serde_json::to_value(store.community_status()?)?)
                })
                .await?
            }
            Request::AgentPending => agent::pending(self).await,
            Request::AgentDecide { id, approve } => {
                Box::pin(agent::decide(self, id, approve)).await
            }
            Request::OnboardingStatus => self.onboarding_status().await,
            Request::OnboardingComplete {
                provider,
                join_network,
                import_history,
            } => {
                self.onboarding_complete(provider, join_network, import_history)
                    .await
            }
            Request::OnboardingRetry => self.onboarding_retry().await,
            Request::ImportCollection { path } => {
                ensure!(path.is_absolute(), "Collection path must be absolute");
                let store = self.store.clone();
                Ok(serde_json::to_value(
                    tokio::task::spawn_blocking(move || store.import_collection(&path)).await??,
                )?)
            }
            Request::ExportCollection {
                path,
                flat,
                include_private,
            } => {
                ensure!(path.is_absolute(), "Collection path must be absolute");
                let store = self.store.clone();
                Ok(serde_json::to_value(
                    tokio::task::spawn_blocking(move || {
                        store.export_collection(&path, flat, include_private)
                    })
                    .await??,
                )?)
            }
            Request::CompactProofs => {
                let store = self.store.clone();
                let compacted =
                    tokio::task::spawn_blocking(move || store.compact_proofs()).await??;
                Ok(json!({"compacted":compacted}))
            }
            Request::OrganizeLibrary => {
                let store = self.store.clone();
                let report =
                    tokio::task::spawn_blocking(move || store.organize_library()).await??;
                Ok(json!({"report":report,"original_files_retained":true}))
            }
            Request::History {
                id,
                include_private,
                after,
            } => {
                let root = self.store.root().to_owned();
                Ok(serde_json::to_value(
                    tokio::task::spawn_blocking(move || {
                        Catalog::open(&root)?.history(&id, include_private, after.as_deref())
                    })
                    .await??,
                )?)
            }
            Request::ReadVersion {
                id,
                include_private,
            } => {
                let root = self.store.root().to_owned();
                Ok(serde_json::to_value(
                    tokio::task::spawn_blocking(move || {
                        Catalog::open(&root)?
                            .document(&id, include_private)?
                            .context("Post not found")
                    })
                    .await??,
                )?)
            }
            Request::Revise {
                interaction,
                parents,
                witness_policy,
                body,
                attachments,
                keep_media,
                idempotency_key,
            } => {
                let policy = witness::prepare(witness_policy).await?;
                let saved = self
                    .revise(
                        parents,
                        body,
                        attachments,
                        keep_media,
                        idempotency_key,
                        interaction,
                    )
                    .await?;
                Ok(witness::after_publish(&self.store, saved, policy).await)
            }
            Request::Withdraw { id, reason } => {
                let store = self.store.clone();
                tokio::task::spawn_blocking(move || {
                    let (record, replayed) = store.withdraw(&id, reason)?;
                    Ok(json!({"path":store.post_path(&record.id)?,"withdrawal":record,"replayed":replayed,"content_retained":true,"public_suppressed":true,"delivered":false,"crossposted":false}))
                }).await?
            }
            Request::LibraryInfo => Ok(
                json!({"format":"mdt.library.v3","document_format":POST_FORMAT,"readable_formats":[POST_FORMAT,WITHDRAWAL_FORMAT],"content_id":"sha256_canonical_markdown","proofs":"Ed25519+ML-DSA-44","front_matter":"toml","profile":self.store.root(),"content_files":self.store.root().join("library"),"contains_private_imports":true,"placement":"signed_metadata","legacy_private_files":self.store.root().join(".mdt/private/imports"),"durable_state":self.store.root().join(".mdt/state"),"private_records":self.store.root().join(".mdt/private/state"),"disposable_indexes":["mdt.sqlite","social-graph.sqlite","private-contacts.sqlite","discovery.sqlite"],"index":self.store.root().join("mdt.sqlite"),"drafts":self.store.root().join("drafts"),"outbox":self.store.root().join("outbox"),"account":self.store.identity().public_key(),"mail_address":self.store.identity().mail_address(),"watcher_requires_explicit_process":true}),
            ),
            Request::IndexRebuild => {
                let store = self.store.clone();
                let discovery = self.discovery.clone();
                tokio::task::spawn_blocking(move || {
                    discovery.rebuild()?;
                    mdt_social::graph::Graph::open(store.root())?.rebuild()?;
                    mdt_social::contacts::Contacts::open(store.root())?.rebuild()?;
                    let mut report = serde_json::to_value(store.rebuild_index()?)?;
                    report["rebuilt_indexes"] = json!([
                        "mdt.sqlite",
                        "social-graph.sqlite",
                        "private-contacts.sqlite",
                        "discovery.sqlite"
                    ]);
                    Ok(report)
                })
                .await?
            }
            Request::FilePath { id } => Ok(json!({"id":id,"path":self.store.post_path(&id)?})),
            Request::DraftNew { path } => {
                ensure!(
                    path.as_ref().is_none_or(|p| p.is_absolute()),
                    "Draft path must be absolute"
                );
                let store = self.store.clone();
                let file = tokio::task::spawn_blocking(move || store.create_draft(path.as_deref()))
                    .await??;
                Ok(json!({"path":file,"signed":false,"published":false}))
            }
            Request::DraftEdit { id, path } => {
                ensure!(
                    path.as_ref().is_none_or(|p| p.is_absolute()),
                    "Draft path must be absolute"
                );
                let store = self.store.clone();
                let file = tokio::task::spawn_blocking(move || {
                    store.create_revision_draft(&id, path.as_deref())
                })
                .await??;
                Ok(json!({"path":file,"signed":false,"published":false,"revision":true}))
            }
            Request::ValidateDraft { path } => {
                ensure!(path.is_absolute(), "Draft path must be absolute");
                let store = self.store.clone();
                Ok(serde_json::to_value(
                    tokio::task::spawn_blocking(move || {
                        mdt_core::draft::prepare(
                            &path,
                            store.blobs(),
                            &store.identity().public_key(),
                        )
                    })
                    .await??,
                )?)
            }
            Request::PublishFile {
                path,
                witness_policy,
                idempotency_key,
                resolve_mentions,
                destinations,
            } => {
                let policy = witness::prepare(witness_policy).await?;
                let saved = self
                    .publish_file(path, idempotency_key, resolve_mentions, destinations)
                    .await?;
                Ok(witness::after_publish(&self.store, saved, policy).await)
            }
            Request::IngestFile { path } => {
                ensure!(path.is_absolute(), "Input path must be absolute");
                let store = self.store.clone();
                Ok(serde_json::to_value(
                    tokio::task::spawn_blocking(move || store.ingest(&path)).await??,
                )?)
            }
            Request::ExportFile { id, path } => {
                ensure!(path.is_absolute(), "Export path must be absolute");
                let store = self.store.clone();
                Ok(serde_json::to_value(
                    tokio::task::spawn_blocking(move || store.export(&id, &path)).await??,
                )?)
            }
            Request::WatchOutbox {
                account,
                destinations,
            } => self.watch_outbox(account, destinations).await,
            Request::AgentNetworkSearch {
                text,
                author,
                cursor,
                limit,
            } => {
                let query = Query {
                    text,
                    author,
                    cursor: cursor.map(|c| serde_json::from_str(&c)).transpose()?,
                    limit,
                };
                let page = self.discovery.client()?.search(query).await?;
                let store = self.store.clone();
                tokio::task::spawn_blocking(move || agent_search::excerpts(&store, page)).await?
            }
            Request::NetworkQuery {
                text,
                author,
                cursor,
                limit,
            } => {
                let query = Query {
                    text,
                    author,
                    cursor: cursor.map(|c| serde_json::from_str(&c)).transpose()?,
                    limit,
                };
                let mut page = self.discovery.client()?.search(query).await?;
                let store = self.store.clone();
                tokio::task::spawn_blocking(move || {
                    page.posts = page
                        .posts
                        .into_iter()
                        .map(|post| {
                            Ok((!post.is_withdrawal() && !store.document_withdrawn(&post)?)
                                .then_some(post))
                        })
                        .collect::<Result<Vec<_>>>()?
                        .into_iter()
                        .flatten()
                        .collect();
                    Ok(serde_json::to_value(page)?)
                })
                .await?
            }
            Request::Fetch { id } => self.fetch(&id).await,
            Request::WitnessInfo { origin } => witness::info(&origin).await,
            Request::WitnessSubmit { id, policy } => witness::submit(&self.store, id, policy).await,
            Request::WitnessCheck {
                id,
                policy,
                offline,
                export,
                by,
            } => witness::check(&self.store, id, policy, offline, export, by).await,
            Request::WitnessVerify {
                id,
                policy,
                proof,
                by,
            } => {
                let store = self.store.clone();
                tokio::task::spawn_blocking(move || {
                    witness::verify(&store, &id, &policy, &proof, by)
                })
                .await?
            }
            Request::NetworkStatus => Ok(serde_json::to_value(self.discovery.snapshot()?)?),
            Request::TrackerConfigure {
                url,
                enabled,
                cache_posts,
                sync_connections,
                bluesky_fallback,
            } => {
                self.discovery.configure(mdt_tracker::local::Config {
                    url,
                    enabled,
                    cache_posts,
                    sync_connections,
                    bluesky_fallback,
                })?;
                let cleanup_warning = if !enabled || !bluesky_fallback {
                    self.discovery
                        .remove_backup(&self.social)
                        .await
                        .err()
                        .map(|error| {
                            format!("{error:#}. The previous record expires within 15 minutes.")
                        })
                } else {
                    None
                };
                self.network_wake.notify_one();
                let mut snapshot = serde_json::to_value(self.discovery.snapshot()?)?;
                if let Some(warning) = cleanup_warning {
                    snapshot["cleanup_warning"] = json!(warning);
                }
                Ok(snapshot)
            }
            Request::BlueskyPeers {
                relay,
                cursor,
                limit,
            } => Ok(serde_json::to_value(
                mdt_tracker::bluesky::bootstrap(&self.social, relay, cursor, limit).await?,
            )?),
            Request::Discover => {
                self.discovery.retry_identity()?;
                Ok(serde_json::to_value(self.discover().await?)?)
            }
            Request::NetworkSeen => {
                self.discovery.mark_seen()?;
                Ok(json!({"seen":true}))
            }
            Request::Lookup { platform, account } => {
                let account = if platform == "bluesky" && !account.starts_with("did:") {
                    self.social.http.bluesky_identity(&account).await?.did
                } else if platform == "x_alias" && !mdt_core::document::valid_id(&account) {
                    mdt_social::aliases::x_hash(&account)?
                } else {
                    account
                };
                Ok(serde_json::to_value(
                    self.discovery
                        .lookup(
                            &self.social,
                            vec![mdt_tracker::protocol::AccountQuery { platform, account }],
                        )
                        .await?,
                )?)
            }
            Request::Outbox => Ok(serde_json::to_value(self.store.social_outbox()?)?),
            Request::Deliver {
                id,
                platform,
                retry_uncertain,
            } => Ok(serde_json::to_value(
                self.social.deliver(&id, &platform, retry_uncertain).await?,
            )?),
            Request::ContactsStatus => Ok(serde_json::to_value(
                mdt_social::contacts::Contacts::open(self.store.root())?.summary()?,
            )?),
            Request::SubstackConnect {
                url,
                import_history,
            } => {
                let publication = self.social.connect_substack(&url).await?;
                let history = if import_history {
                    Some(self.social.import_substack(None, None).await?)
                } else {
                    None
                };
                Ok(json!({"publication":publication,"ownership_verified":false,"history":history}))
            }
            Request::SubstackImport {
                archive,
                publication,
            } => {
                ensure!(
                    archive.as_ref().is_none_or(|path| path.is_absolute()),
                    "Archive path must be absolute"
                );
                Ok(serde_json::to_value(
                    self.social.import_substack(archive, publication).await?,
                )?)
            }
            Request::SubstackDisconnect => {
                self.social.disconnect_substack()?;
                Ok(json!({"disconnected":"substack","local_history_retained":true}))
            }
            Request::ImportContacts { vcard } => {
                let root = self.store.root().to_path_buf();
                tokio::task::spawn_blocking(move || {
                    Ok(serde_json::to_value(
                        mdt_social::contacts::Contacts::open(&root)?.import(&vcard)?,
                    )?)
                })
                .await?
            }
            Request::ImportConnections { platform, restart } => Ok(serde_json::to_value(
                self.social.import_connections(&platform, restart).await?,
            )?),
            Request::Status => Ok(
                json!({"author":self.store.identity().public_key(),"name":self.store.name()?,"profile":self.store.root(),"library":Catalog::open(self.store.root())?.stats(false)?,"scope":"public posts stored on this device","local_only":self.local_only}),
            ),
            Request::Circles => Ok(serde_json::to_value(self.store.circles()?)?),
            Request::VerifyCircleIdentity { publish } => {
                let handle = self.verify_circle_account(publish).await?;
                Ok(json!({"handle":handle,"verified":true}))
            }
            Request::SyncCircles => {
                self.store.set_setting("circle-sync", "on")?;
                self.sync_circles().await?;
                Ok(Value::Null)
            }
            Request::ChooseCircle { owner, id, active } => {
                if active {
                    let handle = self.store.circle_handle(&owner, &id)?;
                    self.check_invitation(&owner, &handle).await?;
                    ensure!(
                        self.store.circle_handle(&owner, &id)? == handle,
                        "The invitation changed. Review it again."
                    );
                }
                self.store.choose_circle(&owner, &id, active)?;
                self.circle_wake.notify_one();
                Ok(Value::Null)
            }
            Request::CopyCircleMembers {
                id,
                source_owner,
                source_id,
            } => {
                self.check_circle_admin(&id).await?;
                self.store
                    .copy_circle_members(&id, &source_owner, &source_id)?;
                self.circle_wake.notify_one();
                Ok(Value::Null)
            }
            Request::SaveCircle { id, label } => {
                let handle = self.verify_circle_account(false).await?;
                let circle = self
                    .store
                    .save_named_circle(id.as_deref(), &label, &handle)?;
                self.circle_wake.notify_one();
                Ok(serde_json::to_value(circle)?)
            }
            Request::CircleMembers { id } => Ok(json!(self.store.circle_members(&id)?)),
            Request::CircleInvitation {
                id,
                recipient,
                active,
                name,
            } => self.circle_invitation(&id, &recipient, &name, active).await,
            Request::AcceptCircle { ticket } => {
                if let Some((owner, handle)) = self.store.invitation_host(&ticket)? {
                    self.check_invitation(&owner, &handle).await?;
                }
                self.store.accept_circle(&ticket)?;
                self.circle_wake.notify_one();
                Ok(Value::Null)
            }
            Request::UnsubscribeCircle { owner, id } => {
                self.store.unsubscribe_circle(&owner, &id)?;
                self.circle_wake.notify_one();
                Ok(Value::Null)
            }
            Request::Post {
                body,
                circle_id,
                witness_policy,
                reply_to,
                attachments,
                idempotency_key,
                resolve_mentions,
                destinations,
            } => {
                ensure!(
                    body.len() <= mdt_core::document::MAX_BODY,
                    "Post exceeds 256 KiB"
                );
                ensure!(
                    attachments.len() <= mdt_core::document::MAX_ATTACHMENTS,
                    "At most 32 attachments per post"
                );
                ensure!(
                    attachments.iter().all(|p| p.is_absolute()),
                    "Attachment paths must be absolute"
                );
                let policy = witness::prepare(witness_policy).await?;
                let store = self.store.clone();
                let media = tokio::task::spawn_blocking(move || {
                    attachments
                        .iter()
                        .map(|p| store.blobs().import(p))
                        .collect::<Result<Vec<_>>>()
                })
                .await??;
                let mut result = self
                    .publish(PublishInput {
                        ai: vec![],
                        feedback: None,
                        body,
                        circle_id,
                        reply_to,
                        attachments: media,
                        idempotency_key,
                        resolve_mentions,
                        destinations,
                    })
                    .await?;
                let id = result["post"]["id"].as_str().unwrap().to_owned();
                result["deliveries"] = self.deliver_queued(&id).await?;
                Ok(witness::after_publish(&self.store, result, policy).await)
            }
            Request::Share { id } => {
                self.store.make_public(&id)?;
                Ok(json!({"id":id,"availability":"public_local","delivered":false}))
            }
            Request::Follow {
                author,
                name,
                enabled,
            } => self.follow(&author, &name, enabled),
            Request::Ticket => {
                let node = self.node().await?;
                let ticket = if self.local_only {
                    node.ticket()?
                } else {
                    node.ready_ticket().await?
                };
                Ok(json!({"ticket":ticket,"local_only":self.local_only}))
            }
            Request::Seeding { mode, network } => {
                self.seeding(
                    serde_json::from_value(json!(mode))
                        .context("Expected seeding mode auto, off, light, or full")?,
                    serde_json::from_value(json!(network))
                        .context("Expected network unknown, metered, or unmetered")?,
                )
                .await
            }
            Request::Sync { ticket, author } => self.sync(&ticket, author.as_deref()).await,
        }
    }

    // Direct CLI requests and reviewed actions share the same implementations.
    // Keep execution separate from the full request dispatcher.
    fn follow(&self, author: &str, name: &str, enabled: bool) -> Result<Value> {
        self.store.follow(author, name, enabled)?;
        Ok(json!({"author":author,"following":enabled}))
    }

    async fn circle_invitation(
        &self,
        id: &str,
        recipient: &str,
        name: &str,
        active: bool,
    ) -> Result<Value> {
        self.check_circle_admin(id).await?;
        let mail = self.store.change_member(id, recipient, name, active)?;
        self.circle_wake.notify_one();
        Ok(json!(mail))
    }

    async fn seeding(
        &self,
        mode: Option<mdt_net::seeding::Mode>,
        network: Option<mdt_net::seeding::Network>,
    ) -> Result<Value> {
        let node = self.node().await?;
        let mut config = node.seeding_status().config;
        let status = if mode.is_some() || network.is_some() {
            config.mode = mode.unwrap_or(config.mode);
            config.network = network.unwrap_or(config.network);
            node.configure_seeding(config).await?
        } else {
            node.seeding_status()
        };
        let mut result = serde_json::to_value(status)?;
        result["traffic"] = serde_json::to_value(node.transfer_status())?;
        Ok(result)
    }

    async fn sync(&self, ticket: &str, author: Option<&str>) -> Result<Value> {
        let node = self.node().await?;
        let result = match author {
            Some(author) => Box::pin(node.sync_author(ticket, author)).await?,
            None => Box::pin(node.sync(ticket)).await?,
        };
        Ok(serde_json::to_value(result)?)
    }

    pub async fn fetch(&self, id: &str) -> Result<Value> {
        ensure!(mdt_core::document::valid_id(id), "Invalid post ID");
        ensure!(
            !self.store.is_withdrawn(id)?,
            "Post is withdrawn; use an explicit local archival read"
        );
        let client = self.discovery.client()?;
        let mut source = "local";
        let mut post = Catalog::open(self.store.root())?.document(id, false)?;
        let mut peer_selection = None;
        let mut needs_peer = post.is_none();
        if let Some(local) = &post {
            for attachment in &local.metadata.attachments {
                if !self.store.public_media_available(attachment)? {
                    needs_peer = true;
                    break;
                }
            }
        }
        if needs_peer {
            let node = self.node().await?;
            let tickets: Vec<_> = client
                .providers(id)
                .await
                .unwrap_or_default()
                .into_iter()
                .map(|peer| peer.presence.ticket)
                .collect();
            if let Ok(Ok(found)) =
                tokio::time::timeout(Duration::from_secs(90), node.fetch_from(&tickets, id)).await
            {
                if post.is_none() {
                    source = "peer";
                }
                post = Some(found.post);
                peer_selection = Some(found.selection);
            } else if post.is_none() {
                // A deadline may interrupt media repair after the verified document
                // was committed. Reuse it rather than downloading the post again.
                post = Catalog::open(self.store.root())?.document(id, false)?;
                if post.is_some() {
                    source = "peer";
                }
            }
        }
        let post = match post {
            Some(post) => post,
            None => {
                source = "tracker_cache";
                let post = client.read_post(id).await?;
                self.store.receive_public(&post)?;
                post
            }
        };
        ensure!(
            !self.store.document_withdrawn(&post)?,
            "Post is withdrawn; use an explicit local archival read"
        );
        let mut pending = Vec::new();
        if needs_peer {
            for attachment in &post.metadata.attachments {
                if let Err(error) = client.download_media(&self.store, attachment).await {
                    pending.push(json!({"hash":attachment.hash,"detail":error.to_string()}));
                }
            }
        }
        Ok(
            json!({"post":post,"source":source,"media_complete":pending.is_empty(),"media_pending":pending,"peer_selection":peer_selection}),
        )
    }

    pub async fn publish(&self, input: PublishInput) -> Result<Value> {
        self.publish_interactive(input, None).await
    }

    async fn publish_interactive(
        &self,
        input: PublishInput,
        interaction: Option<mdt_core::questions::Interaction>,
    ) -> Result<Value> {
        let PublishInput {
            feedback,
            ai,
            body,
            circle_id,
            reply_to,
            attachments,
            idempotency_key,
            resolve_mentions,
            destinations,
        } = input;
        let mut payload = json!({"body":body,"reply_to":reply_to,"attachments":attachments,"resolve_mentions":resolve_mentions,"destinations":destinations});
        if let Some(value) = &interaction {
            payload["interaction"] = json!(value);
        }
        if feedback.is_some() {
            payload["feedback"] = json!(&feedback);
        }
        if !ai.is_empty() {
            payload["ai"] = json!(&ai);
        }
        if let Some(id) = &circle_id {
            payload["circle_id"] = json!(id);
        }
        let fingerprint = hex::encode(Sha256::digest(serde_json::to_vec(&payload)?));
        if let Some(key) = &idempotency_key
            && let Some(post) = self.store.published_request(key, &fingerprint)?
        {
            return Ok(
                json!({"availability":if self.store.is_withdrawn(&post.id)? {"withdrawn_local"} else {"public_local"},"post":post,"replayed":true,"unresolved_mentions":[],"delivered":false}),
            );
        }
        let (body, unresolved) = if resolve_mentions {
            let resolved = self.social.http.mentions(&body).await?;
            (resolved.body, resolved.unresolved)
        } else {
            (body, vec![])
        };
        let plans = self
            .social
            .destinations(&body, &attachments, &destinations)?;
        let body = if let Some(id) = circle_id {
            ensure!(
                reply_to.is_none(),
                "Replies inherit the parent post's audience"
            );
            self.store.owned_audience(&id)?.attach(&body)?
        } else {
            body
        };
        self.check_circle_post(&body, reply_to.as_deref()).await?;
        let store = self.store.clone();
        let post = tokio::task::spawn_blocking(move || {
            store.publish_with_interaction(
                body,
                reply_to,
                attachments,
                idempotency_key
                    .as_deref()
                    .map(|key| (key, fingerprint.as_str())),
                &plans,
                ai,
                feedback,
                interaction,
            )
        })
        .await??;
        Ok(
            json!({"post":post,"replayed":false,"unresolved_mentions":unresolved,"availability":"public_local","delivered":false}),
        )
    }

    pub async fn deliver_queued(&self, id: &str) -> Result<Value> {
        for delivery in self
            .store
            .social_post_outbox(id)?
            .into_iter()
            .filter(|d| d.post_id == id && d.status == "queued")
        {
            // Publication has already committed. A provider failure cannot undo it.
            if let Err(error) = self.social.deliver(id, &delivery.platform, false).await {
                self.store.delivery_state(
                    id,
                    &delivery.platform,
                    "failed",
                    Some(&error.to_string()),
                    None,
                )?;
            }
        }
        Ok(serde_json::to_value(
            self.store
                .social_post_outbox(id)?
                .into_iter()
                .filter(|d| d.post_id == id)
                .collect::<Vec<_>>(),
        )?)
    }
}

const MAX_FRAME: usize = 1024 * 1024;
#[derive(Serialize, Deserialize)]
struct Endpoint {
    address: SocketAddr,
    token: String,
}
#[derive(Serialize, Deserialize)]
struct Frame {
    token: String,
    request: Request,
}
pub struct Server {
    task: JoinHandle<()>,
    background: JoinHandle<()>,
    circle_mail: JoinHandle<()>,
    imports: JoinHandle<()>,
    path: PathBuf,
}
impl Drop for Server {
    fn drop(&mut self) {
        self.task.abort();
        self.background.abort();
        self.imports.abort();
        self.circle_mail.abort();
        let _ = std::fs::remove_file(&self.path);
    }
}

async fn read_frame(stream: &mut TcpStream) -> Result<Vec<u8>> {
    let size = stream.read_u32().await? as usize;
    ensure!(size <= MAX_FRAME, "Agent request exceeds 1 MiB");
    let mut bytes = vec![0; size];
    stream.read_exact(&mut bytes).await?;
    Ok(bytes)
}
async fn write_frame(stream: &mut TcpStream, value: &impl Serialize) -> Result<()> {
    let bytes = serde_json::to_vec(value)?;
    ensure!(bytes.len() <= MAX_FRAME, "Agent response exceeds 1 MiB");
    stream.write_u32(bytes.len() as u32).await?;
    stream.write_all(&bytes).await?;
    stream.flush().await?;
    Ok(())
}
pub async fn listen(host: Arc<Host>) -> Result<Server> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    let token = hex::encode(rand::random::<[u8; 32]>());
    let endpoint = Endpoint {
        address: listener.local_addr()?,
        token: token.clone(),
    };
    let path = host.store.root().join("agent-endpoint.json");
    let mut file = tempfile::NamedTempFile::new_in(host.store.root())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.as_file()
            .set_permissions(std::fs::Permissions::from_mode(0o600))?;
    }
    file.write_all(&serde_json::to_vec(&endpoint)?)?;
    file.as_file().sync_all()?;
    file.persist(&path)?;
    let weak = Arc::downgrade(&host);
    let wake = host.network_wake.clone();
    let device = host.device.clone();
    let background = tokio::spawn(async move {
        loop {
            discovery_schedule::wait(&device, &wake).await;
            let Some(host) = weak.upgrade() else { break };
            if host.device.mobile && !host.device.current().is_some_and(|state| state.foreground) {
                continue;
            }
            if host.discovery.config().is_ok_and(|config| config.enabled) {
                let _ = host.discover().await;
            }
        }
    });
    let weak = Arc::downgrade(&host);
    let wake = host.circle_wake.clone();
    let circle_mail = tokio::spawn(async move {
        loop {
            let Some(host) = weak.upgrade() else { break };
            let enabled = host.mail_sync_enabled().unwrap_or(false);
            if enabled
                && (!host.device.mobile
                    || host.device.current().is_some_and(|state| state.foreground))
            {
                let _ = host.sync_circles().await;
            }
            drop(host);
            tokio::select! {
                _=tokio::time::sleep(Duration::from_secs(45+rand::random::<u64>()%31))=>{},
                _=wake.notified()=>{},
            }
        }
    });
    let weak = Arc::downgrade(&host);
    let wake = host.import_wake.clone();
    let imports = tokio::spawn(async move {
        loop {
            let Some(host) = weak.upgrade() else { break };
            let _ = host.onboarding_import().await;
            drop(host);
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(5)) => {},
                _ = wake.notified() => {},
            }
        }
    });
    let task = tokio::spawn(async move {
        let permits = Arc::new(Semaphore::new(8));
        let mut jobs = JoinSet::new();
        loop {
            tokio::select! {
                incoming=listener.accept()=>{
                    let Ok((mut stream,_))=incoming else{break};let Ok(permit)=permits.clone().try_acquire_owned() else{continue};
                    let host=host.clone();let token=token.clone();
                    jobs.spawn(async move {
                        let _permit=permit;
                        let work=async {
                            let raw=tokio::time::timeout(Duration::from_secs(5),read_frame(&mut stream)).await??;
                            let frame:Frame=serde_json::from_slice(&raw)?;
                            // Constant-work digest comparison; capability never appears in diagnostics.
                            let a=Sha256::digest(frame.token.as_bytes());let b=Sha256::digest(token.as_bytes());
                            ensure!(a.iter().zip(b).fold(0u8,|difference,(a,b)|difference|(a^b))==0,"Unauthorized local agent");
                            let response=match host.call(frame.request).await {Ok(value)=>success(value),Err(e)=>error(&e)};
                            write_frame(&mut stream,&response).await
                        };
                        let _=tokio::time::timeout(Duration::from_secs(300),work).await;
                    });
                },
                _=jobs.join_next(),if !jobs.is_empty()=>{},
            }
        }
    });
    Ok(Server {
        task,
        background,
        circle_mail,
        imports,
        path,
    })
}

/// None means there is no reachable app/daemon. Once connected, never silently retry writes.
pub async fn remote(root: &Path, request: &Request) -> Result<Option<Value>> {
    let path = root.join("agent-endpoint.json");
    if !path.exists() {
        return Ok(None);
    }
    ensure!(
        std::fs::metadata(&path)?.len() <= 4096,
        "Invalid local agent endpoint"
    );
    let endpoint: Endpoint = serde_json::from_slice(&std::fs::read(&path)?)?;
    ensure!(
        endpoint.address.ip().is_loopback(),
        "Agent endpoint must be loopback"
    );
    let mut stream =
        match tokio::time::timeout(Duration::from_secs(2), TcpStream::connect(endpoint.address))
            .await
        {
            Ok(Ok(stream)) => stream,
            Ok(Err(e)) if e.kind() == std::io::ErrorKind::ConnectionRefused => return Ok(None),
            Ok(Err(e)) => return Err(e.into()),
            Err(e) => return Err(e).context("Local agent connection timed out"),
        };
    let result = async {
        write_frame(
            &mut stream,
            &json!({"token":endpoint.token,"request":request}),
        )
        .await?;
        Ok(serde_json::from_slice(&read_frame(&mut stream).await?)?)
    };
    tokio::time::timeout(Duration::from_secs(305), result)
        .await
        .context("Local agent request timed out; retry posts with the same idempotency key")?
        .map(Some)
}

pub fn query(root: &Path, query: Query, include_private: bool) -> Result<Value> {
    Ok(serde_json::to_value(
        Catalog::open(root)?.search(query, include_private)?,
    )?)
}
