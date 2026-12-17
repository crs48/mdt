pub mod activity;
mod community;
pub mod device;
mod fetch;
mod proofs;
pub mod seeding;
pub mod selection;
use activity::{Direction, Kind, Subject};
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use iroh::{Endpoint, EndpointAddr, endpoint::presets};
use mdt_core::{Identity, Store};
use serde::{Deserialize, Serialize};
use std::{io::Write, sync::Arc, time::Duration};
use tokio::{
    sync::Mutex,
    task::{AbortHandle, JoinHandle, JoinSet},
    time::timeout,
};

// v5 metadata and page budgets require an upgraded reader on both ends.
pub const ALPN: &[u8] = b"mdt/posts/4";
const TICKET_DOMAIN: &[u8] = b"MDT peer ticket v1\0";
const MAX_RESPONSE: usize = mdt_core::store::MAX_SYNC_FRAME;
const TIMEOUT: Duration = Duration::from_secs(20);

// Abort ongoing writes and discard queued transport buffers when policy changes.
struct ServingConnection(iroh::endpoint::Connection);
impl Drop for ServingConnection {
    fn drop(&mut self) {
        self.0.close(0u32.into(), b"MDT serving session ended");
    }
}

fn apply_background_limit(policy: &seeding::Controller, connections: &mut Vec<AbortHandle>) {
    if let Some(limit) = policy.background_connection_limit() {
        connections.retain(|task| !task.is_finished());
        for task in connections.iter().skip(limit) {
            task.abort();
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PeerInfo {
    pub address: EndpointAddr,
    pub author: String,
    pub name: String,
    pub epoch: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Ticket {
    info: PeerInfo,
    signature: String,
}

fn ticket_bytes(info: &PeerInfo) -> Result<Vec<u8>> {
    // Ticket encoding is deliberately its own versioned protocol, separate from posts.
    let mut bytes = TICKET_DOMAIN.to_vec();
    bytes.extend(serde_json::to_vec(info)?);
    Ok(bytes)
}

/// Sign a transport address without opening a socket (also useful for offline fixtures).
pub fn encode_ticket(identity: &Identity, info: PeerInfo) -> Result<String> {
    ensure!(
        identity.public_key() == info.author,
        "Ticket signer must match author"
    );
    let signature = identity.sign(&ticket_bytes(&info)?);
    Ok(format!(
        "mdt1:{}",
        URL_SAFE_NO_PAD.encode(serde_json::to_vec(&Ticket { info, signature })?)
    ))
}

pub fn decode_ticket(ticket: &str) -> Result<PeerInfo> {
    ensure!(ticket.len() <= 16 * 1024, "Peer ticket too large");
    let raw = URL_SAFE_NO_PAD.decode(
        ticket
            .trim()
            .strip_prefix("mdt1:")
            .context("Expected an mdt1: peer ticket")?,
    )?;
    let ticket: Ticket = serde_json::from_slice(&raw)?;
    ensure!(
        ticket.info.name.len() <= 80 && ticket.info.epoch.len() == 32,
        "Invalid peer ticket"
    );
    Identity::verify(
        &ticket.info.author,
        &ticket_bytes(&ticket.info)?,
        &ticket.signature,
    )?;
    Ok(ticket.info)
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(tag = "request", rename_all = "snake_case")]
enum Request {
    Community { root: String, digest: String },
    Pull { after: u64 },
    PullAuthor { author: String, after: u64 },
    PullProofs { author: String, after: u64 },
    Get { id: String },
    Blob { hash: String },
}

#[derive(Debug, Serialize)]
pub struct SyncResult {
    pub author: String,
    pub received: usize,
    pub caught_up: bool,
    pub media_received: usize,
    pub media_pending: usize,
    pub peer: PeerInfo,
}

pub struct Node {
    store: Arc<Store>,
    endpoint: Endpoint,
    listener: JoinHandle<()>,
    sync_lock: Mutex<()>,
    seeding: Arc<seeding::Controller>,
    power_monitor: JoinHandle<()>,
    accounting: Arc<selection::Accounting>,
    activity: Arc<activity::Monitor>,
    accounting_monitor: JoinHandle<()>,
}

enum Transport {
    Public,
    Loopback,
    #[cfg(feature = "lab")]
    Isolated(std::net::SocketAddr),
}

impl Node {
    /// Local-only mode binds loopback and disables public relays and discovery.
    pub async fn start(store: Arc<Store>, local_only: bool) -> Result<Self> {
        Self::start_with_device(
            store,
            local_only,
            Arc::new(device::DeviceMonitor::default()),
        )
        .await
    }

    pub async fn start_with_device(
        store: Arc<Store>,
        local_only: bool,
        device: Arc<device::DeviceMonitor>,
    ) -> Result<Self> {
        Self::start_transport(
            store,
            if local_only {
                Transport::Loopback
            } else {
                Transport::Public
            },
            device,
        )
        .await
    }

    /// Development labs only: an explicit interface with no public discovery or relays.
    /// Network namespaces/container policy provide egress isolation; the address may
    /// be a synthetic routable IP in a private virtual network.
    #[cfg(feature = "lab")]
    pub async fn start_isolated(store: Arc<Store>, bind: std::net::SocketAddr) -> Result<Self> {
        ensure!(
            !bind.ip().is_unspecified() && !bind.ip().is_multicast(),
            "Bind a specific lab interface"
        );
        Self::start_transport(
            store,
            Transport::Isolated(bind),
            Arc::new(device::DeviceMonitor::default()),
        )
        .await
    }

    async fn start_transport(
        store: Arc<Store>,
        transport: Transport,
        device: Arc<device::DeviceMonitor>,
    ) -> Result<Self> {
        let key_path = store.root().join("transport.key");
        let bytes = match std::fs::read(&key_path) {
            Ok(bytes) => bytes
                .try_into()
                .map_err(|_| anyhow::anyhow!("Invalid transport key"))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let bytes: [u8; 32] = rand::random();
                let mut options = std::fs::OpenOptions::new();
                options.write(true).create_new(true);
                #[cfg(unix)]
                {
                    use std::os::unix::fs::OpenOptionsExt;
                    options.mode(0o600);
                }
                let mut file = options.open(key_path)?;
                file.write_all(&bytes)?;
                file.sync_all()?;
                bytes
            }
            Err(e) => return Err(e.into()),
        };
        let builder = match transport {
            Transport::Public => Endpoint::builder(presets::N0),
            Transport::Loopback => Endpoint::builder(presets::Minimal)
                .relay_mode(iroh::RelayMode::Disabled)
                .clear_ip_transports()
                .bind_addr("127.0.0.1:0")?,
            #[cfg(feature = "lab")]
            Transport::Isolated(bind) => Endpoint::builder(presets::Minimal)
                .relay_mode(iroh::RelayMode::Disabled)
                .clear_ip_transports()
                .bind_addr(bind)?,
        };
        let builder = builder
            .secret_key(iroh::SecretKey::from_bytes(&bytes))
            .alpns(vec![ALPN.to_vec(), selection::ALPN.to_vec()]);
        let endpoint = builder.bind().await?;
        let accounting = Arc::new(selection::Accounting::open(store.root())?);
        let config = store
            .setting("seeding_config")?
            .map(|raw| serde_json::from_str(&raw))
            .transpose()?
            .unwrap_or_default();
        let seeding = Arc::new(seeding::Controller::with_device(
            config,
            seeding::detect_power().await,
            device.clone(),
        ));
        let checkpoint = accounting.clone();
        let accounting_monitor = tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(10)).await;
                let checkpoint = checkpoint.clone();
                let _ = tokio::task::spawn_blocking(move || checkpoint.flush()).await;
            }
        });
        let monitor_policy = seeding.clone();
        let mobile = device.mobile;
        let power_monitor = tokio::spawn(async move {
            if mobile {
                return;
            }
            loop {
                tokio::time::sleep(Duration::from_secs(30)).await;
                monitor_policy.power(seeding::detect_power().await);
            }
        });
        let accept_policy = seeding.clone();
        let accept_endpoint = endpoint.clone();
        let accept_store = store.clone();
        let accept_accounting = accounting.clone();
        let activity = Arc::new(activity::Monitor::new());
        let accept_activity = activity.clone();
        let listener = tokio::spawn(async move {
            // The listener is the only place that admits connections. Keep
            // handles in arrival order to retire just the excess on a cap change.
            let mut connections = Vec::<AbortHandle>::with_capacity(16);
            let mut handlers = JoinSet::new();
            let mut observations = device.subscribe();
            let mut background = device.subscribe_background();
            let mut freshness = tokio::time::interval(Duration::from_secs(2));
            freshness.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                tokio::select! {
                    _ = background.changed(), if !device.mobile => {
                        apply_background_limit(&accept_policy, &mut connections);
                    }
                    _ = observations.changed(), if device.mobile => {
                        if accept_policy.status().limits.connections == 0 { handlers.abort_all(); }
                    }
                    _ = freshness.tick(), if device.mobile => {
                        if accept_policy.status().limits.connections == 0 { handlers.abort_all(); }
                    }
                    incoming = accept_endpoint.accept() => {
                        let Some(incoming) = incoming else { break; };
                        let limit = accept_policy.status().limits.connections;
                        connections.retain(|task| !task.is_finished());
                        if connections.len() >= limit { incoming.refuse(); continue; }
                        let policy = accept_policy.clone();
                        let store = accept_store.clone();
                        let accounting = accept_accounting.clone();
                        let activity = accept_activity.clone();
                        let task = handlers.spawn(async move {
                            let _ = timeout(Duration::from_secs(120), async {
                                let connection = ServingConnection(timeout(TIMEOUT, incoming).await??);
                                if connection.0.alpn() == selection::ALPN {
                                    let (mut send, mut recv) = timeout(TIMEOUT, connection.0.accept_bi()).await??;
                                    let bytes = timeout(TIMEOUT, recv.read_to_end(64)).await??;
                                    let id = String::from_utf8(bytes)?;
                                    ensure!(mdt_core::document::valid_id(&id), "Invalid availability query");
                                    policy.request()?;
                                    let has_post = tokio::task::spawn_blocking(move || mdt_core::catalog::Catalog::open(store.root())?.document(&id, false).map(|post| post.is_some())).await??;
                                    let status = policy.status();
                                    let hint = selection::Hint {
                                        has_post,
                                        ratio_milli: accounting.status().selection_ratio_milli,
                                        dedicated: status.dedicated(),
                                    };
                                    let bytes = serde_json::to_vec(&hint)?;
                                    policy.reserve(bytes.len() as u64, &mut 0)?;
                                    timeout(TIMEOUT, send.write_all(&bytes)).await??;
                                    send.finish()?;
                                    let _ = timeout(TIMEOUT, send.stopped()).await?;
                                    return Ok::<(), anyhow::Error>(());
                                }
                                let mut session_bytes = 0;
                                // Bounded lifetime and request count; clients resume via durable cursors.
                                for _ in 0..512 {
                                    let (mut send, mut recv) = timeout(TIMEOUT, connection.0.accept_bi()).await??;
                                    let request: Request = serde_json::from_slice(&timeout(TIMEOUT, recv.read_to_end(1024)).await??)?;
                                    policy.request()?;
                                    let store = store.clone();
                                    let mut transfer = None;
                                    let is_proof = matches!(&request, Request::PullProofs { .. });
                                    let response = match request {
                                        Request::Community {root,digest} => {
                                            let reply=tokio::task::spawn_blocking(move || community::reply(&store,&root,&digest)).await??;
                                            Some((reply, false, None))
                                        }
                                        Request::Pull {after} => Some(tokio::task::spawn_blocking(move ||
                                            proofs::pack(store.public_page(after)?, None)
                                        ).await??),
                                        Request::PullAuthor {author, after} => Some(tokio::task::spawn_blocking(move ||
                                            proofs::author_page(&store, &author, after)
                                        ).await??),
                                        Request::PullProofs {author, after} => {
                                            let (bytes, payload) = tokio::task::spawn_blocking(move ||
                                                proofs::updates(&store, &author, after)
                                            ).await??;
                                            Some((bytes, payload, None))
                                        }
                                        Request::Get {id} => {
                                            let post=tokio::task::spawn_blocking(move || mdt_core::catalog::Catalog::open(store.root())?.document(&id,false)).await??;
                                            Some((serde_json::to_vec(&post)?, post.is_some(), Subject::posts(post.as_slice())))
                                        }
                                        Request::Blob {hash} => {
                                            let media = tokio::task::spawn_blocking(move || {
                                                store.open_public_media(&hash).map(|(file, size)| (file, size, hash))
                                            }).await?;
                                            // An unavailable blob ends only this stream. Other
                                            // attachments may be present on the same replica.
                                            if let Ok((file, size, hash)) = media {
                                                let mut file = tokio::fs::File::from_std(file);
                                                policy.reserve(size, &mut session_bytes)?;
                                                let stream = activity.begin(connection.0.remote_id(), Direction::Upload, Kind::Media, Some(size));
                                                stream.describe(Some(Subject::Media(hash)));
                                                timeout(Duration::from_secs(90), async {
                                                    use tokio::io::AsyncReadExt;
                                                    let mut remaining = size;
                                                    let mut chunk = [0u8;64*1024];
                                                    while remaining > 0 {
                                                        ensure!(policy.allows(session_bytes), "Seeding policy changed");
                                                        let limit = remaining.min(chunk.len() as u64) as usize;
                                                        let count = file.read(&mut chunk[..limit]).await?;
                                                        ensure!(count > 0, "Media truncated");
                                                        send.write_all(&chunk[..count]).await?;
                                                        accounting.upload(count as u64);
                                                        stream.progress(count as u64);
                                                        remaining -= count as u64;
                                                    }
                                                    Ok::<_,anyhow::Error>(())
                                                }).await??;
                                                transfer = Some(stream);
                                            }
                                            None
                                        }
                                    };
                                    if let Some((bytes, payload, subject)) = response {
                                        ensure!(bytes.len() <= MAX_RESPONSE, "Response exceeds limit");
                                        policy.reserve(bytes.len().max(1) as u64, &mut session_bytes)?;
                                        let size = bytes.len() as u64;
                                        if payload {
                                            let kind = if is_proof { Kind::Proofs } else { Kind::Posts };
                                            let stream = activity.begin(connection.0.remote_id(), Direction::Upload, kind, Some(size));
                                            stream.describe(subject);
                                            transfer = Some(stream);
                                        }
                                        timeout(TIMEOUT, send.write_all(&bytes)).await??;
                                        if let Some(stream) = &transfer {
                                            accounting.upload(size);
                                            stream.progress(size);
                                        }
                                    }
                                    send.finish()?;
                                    if let Some(stream) = transfer { stream.complete(); }
                                }
                                Ok::<(),anyhow::Error>(())
                            }).await;
                        });
                        connections.push(task);
                    }
                    _ = handlers.join_next(), if !handlers.is_empty() => {
                        connections.retain(|task| !task.is_finished());
                    }
                }
            }
        });
        Ok(Self {
            store,
            endpoint,
            listener,
            sync_lock: Mutex::new(()),
            seeding,
            power_monitor,
            accounting,
            activity,
            accounting_monitor,
        })
    }

    pub fn seeding_status(&self) -> seeding::Status {
        self.seeding.status()
    }

    pub fn transfer_status(&self) -> selection::Status {
        self.accounting.status()
    }

    /// Local session observations, independent of the persisted sharing ratio.
    pub fn transfer_activity(&self) -> activity::Activity {
        self.activity.public_snapshot(&self.store)
    }

    /// Resolve an in-memory transfer row without accepting a hash from the UI.
    /// A signed reference alone does not make a matching local file public.
    /// Callers must still open the file through the verified media path.
    pub fn transfer_media_hash(&self, id: u64) -> Option<String> {
        let hash = self.activity.media_hash(id)?;
        self.store.public_attachment(&hash).ok()??;
        Some(hash)
    }

    pub async fn configure_seeding(&self, config: seeding::Config) -> Result<seeding::Status> {
        let store = self.store.clone();
        tokio::task::spawn_blocking(move || {
            store.set_setting("seeding_config", &serde_json::to_string(&config)?)
        })
        .await??;
        self.seeding.configure(config);
        Ok(self.seeding.status())
    }

    pub fn ticket(&self) -> Result<String> {
        self.ticket_for(self.endpoint.addr())
    }

    /// The public directory needs a reachable relay, not a user's private LAN addresses.
    pub async fn public_ticket(&self) -> Result<String> {
        let _ = timeout(Duration::from_secs(5), self.endpoint.online()).await;
        let mut address = self.endpoint.addr();
        address.addrs.retain(|value| value.is_relay());
        ensure!(!address.is_empty(), "Waiting for a public relay connection");
        self.ticket_for(address)
    }

    fn ticket_for(&self, address: EndpointAddr) -> Result<String> {
        let info = PeerInfo {
            address,
            author: self.store.identity().public_key(),
            name: self.store.name()?,
            epoch: self
                .store
                .setting("sync_epoch")?
                .context("Missing sync epoch")?,
        };
        encode_ticket(self.store.identity(), info)
    }

    pub async fn ready_ticket(&self) -> Result<String> {
        let _ = timeout(Duration::from_secs(5), self.endpoint.online()).await;
        self.ticket()
    }

    /// Replicate only this peer's author, never its entire replicated library.
    pub async fn sync(&self, ticket: &str) -> Result<SyncResult> {
        let author = decode_ticket(ticket)?.author;
        self.sync_author(ticket, &author).await
    }

    /// Explicitly retrieve an author's feed from any willing replica.
    pub async fn sync_author(&self, ticket: &str, author: &str) -> Result<SyncResult> {
        ensure!(mdt_core::document::valid_id(author), "Invalid author");
        let _guard = self
            .sync_lock
            .try_lock()
            .context("A peer sync is already running")?;
        let peer = decode_ticket(ticket)?;
        ensure!(
            peer.address.id != self.endpoint.id(),
            "This is your own peer ticket"
        );
        let peer_key = format!("{}:{}:author:{}", peer.address.id, peer.epoch, author);
        let connection = timeout(TIMEOUT, self.endpoint.connect(peer.address.clone(), ALPN))
            .await
            .context("Peer connection timed out")??;
        let mut result = async {
            let mut received = 0;
            let mut initial_head = None;
            for _ in 0..256 {
                let store = self.store.clone();
                let key = peer_key.clone();
                let previous =
                    tokio::task::spawn_blocking(move || store.peer_cursor(&key)).await??;
                let (mut send, mut recv) = timeout(TIMEOUT, connection.open_bi()).await??;
                timeout(
                    TIMEOUT,
                    send.write_all(&serde_json::to_vec(&Request::PullAuthor {
                        author: author.into(),
                        after: previous,
                    })?),
                )
                .await??;
                send.finish()?;
                let transfer = self.activity.begin(
                    connection.remote_id(),
                    Direction::Download,
                    Kind::Posts,
                    None,
                );
                let bytes = timeout(TIMEOUT, recv.read_to_end(MAX_RESPONSE)).await??;
                let len = bytes.len();
                let store = self.store.clone();
                let key = peer_key.clone();
                let expected = author.to_owned();
                let (added, count, more, head, subject) = tokio::task::spawn_blocking(move || {
                    let (page, head) = proofs::unpack(&bytes, &expected, previous)?;
                    let added = store.ingest_page(&key, previous, &page)?;
                    Ok::<_, anyhow::Error>((
                        added,
                        page.posts.len(),
                        page.more,
                        head,
                        Subject::posts(&page.posts),
                    ))
                })
                .await??;
                received += added;
                if count > 0 {
                    self.accounting.download(len as u64);
                    transfer.describe(subject);
                    transfer.progress(len as u64);
                    transfer.complete();
                } else {
                    transfer.empty();
                }
                // Only a complete fresh import already installed all of the
                // proofs it saw. Duplicates may still have old singleton proofs.
                if previous == 0 {
                    initial_head = head;
                }
                if added != count {
                    initial_head = None;
                }
                if !more {
                    // A signed proof can change long after the immutable post was replicated.
                    let caught_up = self
                        .pull_proofs(&connection, &peer_key, author, initial_head)
                        .await?;
                    return Ok(SyncResult {
                        author: author.into(),
                        received,
                        caught_up,
                        media_received: 0,
                        media_pending: 0,
                        peer,
                    });
                }
            }
            Ok(SyncResult {
                author: author.into(),
                received,
                caught_up: false,
                media_received: 0,
                media_pending: 0,
                peer,
            })
        }
        .await;
        if let Ok(result) = &mut result {
            let missing = self.missing_media_by_author(author).await?;
            let mut budget = 128 * 1024 * 1024u64;
            result.media_pending = missing.len();
            for attachment in missing {
                if attachment.size > budget {
                    break;
                }
                budget -= attachment.size;
                let download = self.download_attachment(&connection, attachment);
                if matches!(timeout(Duration::from_secs(90), download).await, Ok(Ok(()))) {
                    result.media_received += 1;
                    result.media_pending -= 1;
                }
            }
            // A full batch can hide additional files. Check for the next batch
            // before reporting completion without exceeding the download limit.
            if result.media_received == mdt_core::store::MAX_SYNC_MEDIA {
                result.media_pending = self.missing_media_by_author(author).await?.len();
            }
        }
        // Optional final stream. An older server can close it without losing posts.
        if let Ok(done) = &result {
            let delivered = done.received > 0 || done.media_received > 0;
            let _ = timeout(
                Duration::from_secs(4),
                community::pull(
                    self.store.clone(),
                    &connection,
                    &done.peer.author,
                    delivered,
                ),
            )
            .await;
        }
        connection.close(0u32.into(), b"sync complete");
        result
    }

    async fn missing_media_by_author(&self, author: &str) -> Result<Vec<mdt_core::Attachment>> {
        let store = self.store.clone();
        let author = author.to_owned();
        tokio::task::spawn_blocking(move || store.missing_media_by_author(&author)).await?
    }

    async fn download_attachment(
        &self,
        connection: &iroh::endpoint::Connection,
        attachment: mdt_core::Attachment,
    ) -> Result<()> {
        use tokio::io::AsyncWriteExt;
        let (mut send, mut recv) = connection.open_bi().await?;
        send.write_all(&serde_json::to_vec(&Request::Blob {
            hash: attachment.hash.clone(),
        })?)
        .await?;
        send.finish()?;
        let transfer = self.activity.begin(
            connection.remote_id(),
            Direction::Download,
            Kind::Media,
            Some(attachment.size),
        );
        transfer.describe(Some(Subject::Media(attachment.hash.clone())));
        let tmp = self.store.blobs().temporary()?;
        let mut file = tokio::fs::File::from_std(tmp.reopen()?);
        let mut received = 0u64;
        let mut chunk = [0u8; 64 * 1024];
        while let Some(count) = recv.read(&mut chunk).await? {
            received += count as u64;
            ensure!(
                received <= attachment.size,
                "Peer sent oversized attachment"
            );
            transfer.progress(count as u64);
            file.write_all(&chunk[..count]).await?;
        }
        file.flush().await?;
        drop(file);
        let store = self.store.clone();
        tokio::task::spawn_blocking(move || store.receive_public_media(tmp, &attachment)).await??;
        self.accounting.download(received);
        transfer.complete();
        Ok::<(), anyhow::Error>(())
    }

    /// Fetch only the requested public document and its signed attachments.
    pub async fn fetch(&self, ticket: &str, id: &str) -> Result<(mdt_core::Document, usize)> {
        ensure!(mdt_core::document::valid_id(id), "Invalid post ID");
        let _guard = self
            .sync_lock
            .try_lock()
            .context("A peer sync is already running")?;
        let peer = decode_ticket(ticket)?;
        ensure!(
            peer.address.id != self.endpoint.id(),
            "This is your own peer ticket"
        );
        let connection = timeout(TIMEOUT, self.endpoint.connect(peer.address, ALPN)).await??;
        let result = async {
            let (mut send, mut recv) = timeout(TIMEOUT, connection.open_bi()).await??;
            timeout(
                TIMEOUT,
                send.write_all(&serde_json::to_vec(&Request::Get { id: id.into() })?),
            )
            .await??;
            send.finish()?;
            let transfer = self.activity.begin(
                connection.remote_id(),
                Direction::Download,
                Kind::Posts,
                None,
            );
            let bytes = timeout(TIMEOUT, recv.read_to_end(MAX_RESPONSE)).await??;
            let post: mdt_core::Document =
                serde_json::from_slice::<Option<_>>(&bytes)?.context("Post not found on peer")?;
            ensure!(post.id == id, "Peer returned a different post");
            transfer.progress(bytes.len() as u64);
            self.store.receive_public(&post)?;
            transfer.describe(Subject::posts(std::slice::from_ref(&post)));
            self.accounting.download(bytes.len() as u64);
            transfer.complete();
            ensure!(
                !self.store.document_withdrawn(&post)?,
                "Post is withdrawn; retained content is available only through local archival reads"
            );
            let mut media_received = 0;
            for attachment in &post.metadata.attachments {
                if !self.store.public_media_available(attachment)?
                    && matches!(
                        timeout(
                            Duration::from_secs(90),
                            self.download_attachment(&connection, attachment.clone())
                        )
                        .await,
                        Ok(Ok(()))
                    )
                {
                    media_received += 1;
                }
            }
            Ok((post, media_received))
        }
        .await;
        connection.close(0u32.into(), b"fetch complete");
        result
    }

    pub async fn close(&self) {
        self.endpoint.close().await;
        self.listener.abort();
        self.power_monitor.abort();
        self.accounting_monitor.abort();
        let accounting = self.accounting.clone();
        let _ = tokio::task::spawn_blocking(move || accounting.flush()).await;
    }
}

impl Drop for Node {
    fn drop(&mut self) {
        self.listener.abort();
        self.power_monitor.abort();
        self.accounting_monitor.abort();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use device::{BackgroundConfig, BackgroundConnections, BackgroundUpload, DeviceMonitor};

    #[tokio::test]
    async fn background_retains_existing_jobs_until_an_explicit_restriction() {
        let device = Arc::new(DeviceMonitor::new(false));
        let policy = seeding::Controller::with_device(
            seeding::Config::default(),
            seeding::Power::Unknown,
            device.clone(),
        );
        let mut tasks = JoinSet::new();
        let mut connections = vec![
            tasks.spawn(std::future::pending::<()>()),
            tasks.spawn(std::future::pending::<()>()),
        ];
        device.set_backgrounded(true);
        apply_background_limit(&policy, &mut connections);
        tokio::task::yield_now().await;
        assert!(connections.iter().all(|task| !task.is_finished()));
        device.configure_background(BackgroundConfig {
            connections: BackgroundConnections::One,
            ..BackgroundConfig::default()
        });
        apply_background_limit(&policy, &mut connections);
        let finished = timeout(Duration::from_secs(1), tasks.join_next())
            .await
            .unwrap()
            .unwrap();
        assert!(finished.unwrap_err().is_cancelled());
        assert!(!connections[0].is_finished());
        assert!(connections[1].is_finished());
        device.configure_background(BackgroundConfig {
            upload: BackgroundUpload::Paused,
            ..BackgroundConfig::default()
        });
        apply_background_limit(&policy, &mut connections);
        let finished = timeout(Duration::from_secs(1), tasks.join_next())
            .await
            .unwrap()
            .unwrap();
        assert!(finished.unwrap_err().is_cancelled());
        assert!(connections.iter().all(AbortHandle::is_finished));
    }
}
