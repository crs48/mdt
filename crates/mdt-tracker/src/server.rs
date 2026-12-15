use crate::{
    archive::Archive,
    backend::Backend,
    config::Config,
    protocol::{Announcement, BlueskyLink, Lookup, PublicPost},
    registry::Registry,
};
use anyhow::{Context, ensure};
use axum::{
    Json, Router,
    body::Body,
    extract::{DefaultBodyLimit, Path, Request, State},
    http::{HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use http_body_util::BodyExt;
use mdt_core::circle_mail::{Envelope, MailItem, ReadInbox};
use serde_json::{Value, json};
use std::{path::PathBuf, sync::Arc};
use tokio::io::AsyncWriteExt;
use tokio::sync::Semaphore;
use tower_http::{services::ServeDir, set_header::SetResponseHeaderLayer};

pub struct Server {
    pub(crate) rooms: crate::drafts::Rooms,
    pub witness: Option<crate::witness::gossip::Witness>,
    _directory_lock: std::fs::File,
    pub registry: Backend,
    pub archive: Archive,
    classic: Vec<Archive>,
    pub config: Config,
    pub draining: std::sync::atomic::AtomicBool,
    requests: std::sync::atomic::AtomicU64,
    failures: std::sync::atomic::AtomicU64,
    media_reads: Arc<Semaphore>,
    pub tasks: tokio_util::task::TaskTracker,
    pub http: mdt_social::http::SafeHttp,
    pub blobs: mdt_core::BlobStore,
    expensive: Arc<Semaphore>,
    uploads: Arc<Semaphore>,
    database_jobs: Arc<Semaphore>,
    budget: std::sync::Mutex<(u64, u32)>,
    write_token: Option<String>,
}
impl Server {
    pub fn open(root: &std::path::Path) -> anyhow::Result<Arc<Self>> {
        Self::configured(
            Config::at(root),
            None,
            Archive::local(&root.join("archive"))?,
        )
    }
    pub fn configured(
        config: Config,
        database_url: Option<&str>,
        archive: Archive,
    ) -> anyhow::Result<Arc<Self>> {
        config.validate()?;
        anyhow::ensure!(
            database_url.is_none() || archive.is_remote(),
            "PostgreSQL replicas require a shared S3 archive"
        );
        mdt_core::identity::private_directory(&config.data)?;
        let directory_lock = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(config.data.join("tracker.lock"))?;
        directory_lock
            .try_lock()
            .context("Tracker data directory is already in use")?;
        let mut classic = Vec::new();
        if config.preserve_classic {
            ensure!(
                database_url.is_none() && !archive.is_remote(),
                "Classic links require local storage"
            );
            ensure!(
                config.data.join("tracker.sqlite").is_file(),
                "Classic tracker index is missing. Verify the persistent mount."
            );
            for name in ["archive-v4", "archive"] {
                let root = config.data.join(name);
                if root.try_exists()? {
                    ensure!(root.symlink_metadata()?.is_dir(), "Invalid classic archive");
                    classic.push(Archive::existing_local(&root)?);
                }
            }
        }
        let witness = config
            .witness
            .as_ref()
            .map(|scope| crate::witness::gossip::Witness::open(&config.data, scope))
            .transpose()?;
        Ok(Arc::new(Self {
            witness,
            classic,
            _directory_lock: directory_lock,
            registry: Backend::open(&config, database_url)?,
            http: mdt_social::http::SafeHttp::new()?,
            blobs: mdt_core::BlobStore::open(&config.data)?,
            expensive: Arc::new(Semaphore::new(4)),
            uploads: Arc::new(Semaphore::new(config.uploads)),
            database_jobs: Arc::new(Semaphore::new(config.database_jobs)),
            rooms: Default::default(),
            budget: std::sync::Mutex::new((mdt_core::now(), 0)),
            write_token: std::env::var("MDT_WRITE_TOKEN")
                .ok()
                .filter(|s| !s.is_empty()),
            media_reads: Arc::new(Semaphore::new(4)),
            tasks: tokio_util::task::TaskTracker::new(),
            archive,
            config,
            draining: std::sync::atomic::AtomicBool::new(false),
            requests: std::sync::atomic::AtomicU64::new(0),
            failures: std::sync::atomic::AtomicU64::new(0),
        }))
    }
    pub async fn startup(self: &Arc<Self>) -> anyhow::Result<()> {
        self.database(|db| db.ready()).await?;
        ensure!(
            !self.config.data.join("recovering").exists(),
            "Interrupted recovery; run mdt-tracker replay before serving"
        );
        ensure!(
            !self.database(Backend::pending_publications).await?,
            "Unfinished publication; run mdt-tracker replay before serving"
        );
        if self.config.content
            && self.database(|db| db.document_count()).await? == 0
            && self.archive.has_receipts().await?
        {
            anyhow::bail!(
                "Archive has records but index is empty; run mdt-tracker replay before serving"
            );
        }
        if let Some(archived) = self.archive.s3_media_bytes().await? {
            self.database(move |db| {
                // The first replica seeds the counter. Later startups must
                // preserve reservations, including incomplete uploads.
                db.initialize_media(archived)?;
                ensure!(
                    db.media_usage()? >= archived,
                    "S3 archive exceeds recorded usage; run mdt-tracker replay before serving"
                );
                Ok(())
            })
            .await?;
        }
        self.archive.ready().await
    }
    /// Offline replay; an interrupted or invalid archive leaves serving disabled.
    /// Clear/recreate only the projection before invoking to do a full rebuild.
    pub async fn replay(self: &Arc<Self>) -> anyhow::Result<u64> {
        use futures_util::TryStreamExt;
        let marker = self.config.data.join("recovering");
        std::fs::File::create(&marker)?.sync_all()?;
        std::fs::File::open(&self.config.data)?.sync_all()?;
        let state = self.clone();
        let _recovery = tokio::task::spawn_blocking(move || match &state.registry {
            Backend::Postgres(db) => Ok(Some(db.begin_recovery()?)),
            _ => Ok::<_, anyhow::Error>(None),
        })
        .await??;
        let mut records = self.archive.receipts();
        let (mut posts, mut notices, mut post_bytes) = (0i64, 0i64, 0i64);
        while let Some(meta) = records.try_next().await? {
            let key = meta.location.as_ref();
            let id = key
                .strip_prefix("receipts/")
                .and_then(|s| s.strip_suffix(".json"))
                .context("Unexpected archive receipt key")?;
            let receipt = self.archive.receipt(id).await?;
            // Bound the in-progress projection even when every notice arrives
            // first. At most one notice per ordinary slot can earn a credit.
            let post = &receipt.publication.post;
            if post.is_withdrawal() {
                notices += 1;
            } else {
                posts += 1;
                post_bytes += serde_json::to_vec(post)?.len() as i64;
            }
            self.config
                .limits
                .check_usage(posts.max(notices), post_bytes)?;
            let state = self.clone();
            tokio::task::spawn_blocking(move || {
                state
                    .registry
                    .project_document(&receipt.publication.post, true, || Ok(()))
            })
            .await??;
        }
        let state = self.clone();
        // Receipt listing order is arbitrary. Check the final net usage only
        // after matching every withdrawal to any retained author/root pair.
        let archived = self.archive.s3_media_bytes().await?;
        tokio::task::spawn_blocking(move || state.registry.finish_replay(archived)).await??;
        std::fs::remove_file(marker)?;
        std::fs::File::open(&self.config.data)?.sync_all()?;
        Ok(posts as u64 + notices as u64)
    }
    // Bound the blocking queue as well as the database lock. Cancellation keeps the
    // permit with the actual job, so timed-out clients cannot accumulate hidden work.
    async fn database<T: Send + 'static>(
        self: &Arc<Self>,
        f: impl FnOnce(&Backend) -> anyhow::Result<T> + Send + 'static,
    ) -> anyhow::Result<T> {
        let permit = self
            .database_jobs
            .clone()
            .try_acquire_owned()
            .map_err(|_| anyhow::anyhow!("Tracker database is busy"))?;
        let state = self.clone();
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            state.registry.ready()?;
            f(&state.registry)
        })
        .await?
    }

    pub(crate) async fn write_budget(self: &Arc<Self>) -> anyhow::Result<()> {
        if matches!(self.registry, Backend::Postgres(_)) {
            return self
                .database(|db| match db {
                    Backend::Postgres(db) => db.write_budget(),
                    _ => unreachable!(),
                })
                .await;
        }
        let now = mdt_core::now();
        let mut budget = self
            .budget
            .lock()
            .map_err(|_| anyhow::anyhow!("Tracker busy"))?;
        if now.saturating_sub(budget.0) >= 60 {
            *budget = (now, 0);
        }
        ensure!(
            budget.1 < self.config.limits.writes_per_minute,
            "Tracker write capacity reached; retry in one minute"
        );
        budget.1 += 1;
        Ok(())
    }
}
struct Error(anyhow::Error);
impl<E: Into<anyhow::Error>> From<E> for Error {
    fn from(value: E) -> Self {
        Self(value.into())
    }
}
impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let message = self.0.to_string();
        let status = if matches!(
            self.0.downcast_ref::<object_store::Error>(),
            Some(object_store::Error::NotFound { .. })
        ) {
            StatusCode::NOT_FOUND
        } else if message.contains("recovery")
            || message.contains("unavailable")
            || self.0.is::<std::io::Error>()
            || self.0.is::<object_store::Error>()
            || self.0.is::<rusqlite::Error>()
            || self.0.is::<r2d2_postgres::postgres::Error>()
            || self.0.is::<r2d2::Error>()
        {
            StatusCode::SERVICE_UNAVAILABLE
        } else if message.contains("not found") {
            StatusCode::NOT_FOUND
        } else if message.contains("capacity") || message.contains("busy") {
            StatusCode::TOO_MANY_REQUESTS
        } else {
            StatusCode::BAD_REQUEST
        };
        // Backend errors can contain filesystem paths or object-store URLs.
        let public = status.canonical_reason().unwrap_or("Request failed");
        (status, Json(json!({"error":{"message":public}}))).into_response()
    }
}
type Result<T> = std::result::Result<Json<T>, Error>;
pub fn router(state: Arc<Server>, web: PathBuf) -> Router {
    let index = web.join("index.html");
    Router::new()
        .route("/health",get(||async {Json(json!({"status":"ok"}))}))
        .route("/ready",get(ready))
        .route("/metrics",get(metrics))
        .route("/v1/info",get(info))
        .route("/v1/communities",get(communities))
        .route("/v1/communities/{community}/posts",get(community_posts))
        .route("/v1/witness",post(observe_post))
        .route("/v1/witness/heads",get(witness_heads))
        .route("/v1/witness/receipts/{id}",get(witness_receipt))
        .route("/v1/witness/consistency/{from}/{to}",get(consistency))
        .route("/v1/drafts",post(crate::drafts::exchange))
        .route("/v1/announce",post(announce))
        .route("/v1/accounts/bluesky",post(link_bluesky))
        .route("/v1/circle-mail/put",post(put_mail))
        .route("/v1/circle-mail/read",post(read_mail))
        .route("/v1/lookup",post(lookup))
        .route("/v1/peers/{author}",get(peer))
        .route("/v1/providers/{id}",get(providers))
        .route("/v1/search",post(search))
        .route("/v1/posts",post(cache_post))
        .route("/v1/posts/{id}",get(read_post))
        .route("/v1/media/{hash}",get(read_media).put(upload_media).layer(DefaultBodyLimit::disable()))
        .route("/v1/{*path}",get(||async {(StatusCode::NOT_FOUND,Json(json!({"error":{"message":"Unknown API route"}})))}))
        .route_layer(SetResponseHeaderLayer::overriding(axum::http::header::CACHE_CONTROL,HeaderValue::from_static("no-store")))
        .fallback_service(ServeDir::new(web).not_found_service(tower_http::services::ServeFile::new(index)))
        .layer(DefaultBodyLimit::max(600*1024))
        .layer(SetResponseHeaderLayer::if_not_present(axum::http::header::X_CONTENT_TYPE_OPTIONS,HeaderValue::from_static("nosniff")))
        .layer(SetResponseHeaderLayer::if_not_present(axum::http::header::REFERRER_POLICY,HeaderValue::from_static("no-referrer")))
        .layer(SetResponseHeaderLayer::if_not_present(axum::http::header::CONTENT_SECURITY_POLICY,HeaderValue::from_static("default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; media-src 'self' blob:; font-src 'self'; connect-src 'self'; frame-src https://www.youtube-nocookie.com https://open.spotify.com https://platform.twitter.com https://player.vimeo.com; object-src 'none'; base-uri 'none'; frame-ancestors 'none'")))
        .layer(axum::middleware::from_fn_with_state(state.clone(), observe))
        .with_state(state)
}
async fn communities(State(state): State<Arc<Server>>) -> Json<Vec<crate::communities::Community>> {
    Json(crate::communities::directory(&state))
}

async fn community_posts(
    State(state): State<Arc<Server>>,
    Path(community): Path<String>,
) -> Result<Vec<crate::communities::Item>> {
    let permit = state
        .expensive
        .clone()
        .try_acquire_owned()
        .context("Tracker busy")?;
    let reader = state.clone();
    Ok(Json(
        state
            .database(move |db| {
                let _permit = permit;
                crate::communities::page(&reader, db, &community)
            })
            .await?,
    ))
}

async fn info(State(state): State<Arc<Server>>) -> Json<Value> {
    let witness = state.witness.as_ref().map(|w| w.descriptor());
    Json(
        json!({"protocol":"mdt.tracker/1","presence_ttl_seconds":900,"account_ttl_seconds":86400,
        "private_contact_discovery":false,"x_oauth_configured":false,"witness":witness}),
    )
}

async fn observe_post(
    State(state): State<Arc<Server>>,
    Json(request): Json<crate::witness::Submission>,
) -> Result<Value> {
    let witness = state.witness.as_ref().context("Witness disabled")?;
    witness
        .scope
        .accepts(&request.post)
        .then_some(())
        .context("Outside this community's admission policy")?;
    state.write_budget().await?;
    let permit = state
        .expensive
        .clone()
        .try_acquire_owned()
        .context("Witness verification busy")?;
    let writer = state.clone();
    let observed_at = state
        .database(move |_| {
            let _permit = permit;
            let witness = writer.witness.as_ref().context("Witness disabled")?;
            request.verify(
                &witness.log.key(),
                &witness.scope.community,
                mdt_core::now(),
            )?;
            // Sample only after both proofs pass. No body or media enters custody.
            witness.log.record(&request.post, mdt_core::now())
        })
        .await?;
    Ok(Json(json!({"observed_at":observed_at})))
}

async fn witness_heads(
    State(state): State<Arc<Server>>,
) -> Result<Vec<crate::witness::Checkpoint>> {
    let reader = state.clone();
    Ok(Json(
        state
            .database(move |_| {
                reader
                    .witness
                    .as_ref()
                    .context("Witness disabled")?
                    .heads(mdt_core::now())
            })
            .await?,
    ))
}

async fn witness_receipt(
    State(state): State<Arc<Server>>,
    Path(id): Path<String>,
    headers: axum::http::HeaderMap,
) -> Result<Option<crate::witness::Receipt<crate::witness::WireCheckpoint>>> {
    mdt_core::document::valid_id(&id)
        .then_some(())
        .context("Invalid post ID")?;
    let known = headers
        .get(crate::witness::KNOWN_ROOT)
        .and_then(|h| h.to_str().ok());
    let reader = state.clone();
    Ok(Json(
        state
            .database(move |_| {
                reader
                    .witness
                    .as_ref()
                    .context("Witness disabled")?
                    .log
                    .receipt(&id, mdt_core::now())
            })
            .await?
            .map(|receipt| receipt.for_wire(known)),
    ))
}

async fn consistency(
    State(state): State<Arc<Server>>,
    Path((from, to)): Path<(u64, u64)>,
) -> Result<Vec<String>> {
    let reader = state.clone();
    Ok(Json(
        state
            .database(move |_| {
                reader
                    .witness
                    .as_ref()
                    .context("Witness disabled")?
                    .log
                    .consistency(from, to)
            })
            .await?,
    ))
}

async fn announce(
    State(state): State<Arc<Server>>,
    Json(value): Json<Announcement>,
) -> Result<Value> {
    state.write_budget().await?;
    let expires_at = value.presence.expires_at;
    state
        .database(move |db| db.announce(&value, mdt_core::now()))
        .await?;
    Ok(Json(json!({"accepted":true,"expires_at":expires_at})))
}
async fn link_bluesky(
    State(state): State<Arc<Server>>,
    Json(value): Json<BlueskyLink>,
) -> Result<crate::protocol::Binding> {
    state.write_budget().await?;
    let _permit = state
        .expensive
        .try_acquire()
        .map_err(|_| anyhow::anyhow!("Tracker verification is busy"))?;
    let binding = Registry::verify_bluesky(&state.http, &value.did, &value.author).await?;
    Ok(Json(
        state
            .database(move |db| {
                db.bind_verified(&binding)?;
                Ok(binding)
            })
            .await?,
    ))
}
async fn put_mail(State(state): State<Arc<Server>>, Json(m): Json<Envelope>) -> Result<()> {
    state.write_budget().await?;
    state.database(move |db| db.put_mail(&m)).await?;
    Ok(Json(()))
}
async fn read_mail(
    State(state): State<Arc<Server>>,
    Json(r): Json<ReadInbox>,
) -> Result<Vec<MailItem>> {
    Ok(Json(state.database(move |db| db.read_mail(&r)).await?))
}
async fn lookup(
    State(state): State<Arc<Server>>,
    Json(value): Json<Lookup>,
) -> Result<Vec<crate::protocol::Match>> {
    Ok(Json(
        state
            .database(move |db| db.lookup(&value.accounts, mdt_core::now()))
            .await?,
    ))
}
async fn peer(
    State(state): State<Arc<Server>>,
    Path(author): Path<String>,
) -> Result<Option<Announcement>> {
    Ok(Json(
        state
            .database(move |db| db.presence(&author, mdt_core::now()))
            .await?,
    ))
}
async fn providers(
    State(state): State<Arc<Server>>,
    Path(id): Path<String>,
) -> Result<Vec<Announcement>> {
    Ok(Json(
        state
            .database(move |db| db.providers(&id, mdt_core::now()))
            .await?,
    ))
}
async fn cache_post(
    State(state): State<Arc<Server>>,
    Json(value): Json<PublicPost>,
) -> Result<Value> {
    state
        .config
        .content
        .then_some(())
        .context("Content custody is disabled")?;
    state.write_budget().await?;
    value.verify(mdt_core::now())?;
    let permit = state
        .expensive
        .clone()
        .try_acquire_owned()
        .context("Tracker archive is busy")?;
    // Detached durable acceptance continues to its projection commit on disconnect.
    let storage = state.clone();
    let id = state
        .tasks
        .spawn(async move {
            let _permit = permit;
            let post = value.post.clone();
            let archive = storage.archive.clone();
            let runtime = tokio::runtime::Handle::current();
            storage
                .database(move |db| {
                    // Run on the bounded blocking worker. Reserve capacity first,
                    // then persist the receipt under the writer lock before SQL
                    // commit so recovery cannot race an in-flight acceptance.
                    db.project_document(&post, false, || runtime.block_on(archive.accept(value)))?;
                    Ok(post.id)
                })
                .await
        })
        .await??;
    Ok(Json(json!({"stored":true,"id":id})))
}
async fn read_post(State(state): State<Arc<Server>>, Path(id): Path<String>) -> Result<Value> {
    state
        .config
        .content
        .then_some(())
        .context("Content custody is disabled")?;
    let classic = state.config.preserve_classic;
    Ok(Json(
        state
            .database(move |db| {
                if classic && let Backend::Sqlite(registry) = db {
                    return registry.public_value(&id);
                }
                Ok(serde_json::to_value(db.document(&id)?)?)
            })
            .await?,
    ))
}

async fn upload_media(
    State(state): State<Arc<Server>>,
    Path(hash): Path<String>,
    request: Request,
) -> Result<Value> {
    state.write_budget().await?;
    state
        .config
        .media
        .then_some(())
        .context("Media custody is disabled")?;
    let permit = state
        .uploads
        .clone()
        .try_acquire_owned()
        .map_err(|_| anyhow::anyhow!("Tracker upload capacity reached"))?;
    let media_hash = hash.clone();
    let bound = state.database(move |db| db.media(&media_hash)).await?;
    let temp = state.blobs.temporary()?;
    let mut file = tokio::fs::File::from_std(temp.as_file().try_clone()?);
    let mut body = request.into_body();
    let mut received = 0u64;
    tokio::time::timeout(std::time::Duration::from_secs(90), async {
        while let Some(frame) = body.frame().await {
            if let Ok(bytes) = frame?.into_data() {
                received += bytes.len() as u64;
                ensure!(received <= bound.size, "Media exceeds signed size");
                file.write_all(&bytes).await?;
            }
        }
        file.flush().await?;
        Ok::<_, anyhow::Error>(())
    })
    .await
    .context("Media upload timed out")??;
    drop(file);
    let media_hash = hash.clone();
    let attachment = state
        .database(move |db| db.media_exact(&media_hash, received, ""))
        .await?;
    let storage = state.clone();
    // Keep the permit through durable admission and creation, even on
    // disconnect. Remote archives use only a temporary file on this replica.
    state
        .tasks
        .spawn(async move {
            let _permit = permit;
            let path = if storage.archive.is_remote() {
                temp.path().to_owned()
            } else {
                let owner = storage.clone();
                let saved = attachment.clone();
                tokio::task::spawn_blocking(move || owner.blobs.commit(temp, &saved)).await??;
                storage.blobs.path(&attachment.hash)?
            };
            let digest = attachment.hash.clone();
            let reserve = storage.database(move |db| db.reserve_media(&digest, received as i64));
            storage.archive.put_media(&attachment, &path, reserve).await
        })
        .await??;
    Ok(Json(json!({"stored":true,"hash":hash})))
}

async fn read_media(
    State(state): State<Arc<Server>>,
    Path(hash): Path<String>,
) -> std::result::Result<Response, Error> {
    state
        .config
        .media
        .then_some(())
        .context("Media custody is disabled")?;
    let permit = state
        .media_reads
        .clone()
        .try_acquire_owned()
        .context("Tracker media is busy")?;
    let media_hash = hash.clone();
    let bound = state.database(move |db| db.media(&media_hash)).await?;
    // Local files follow the same digest and suppression checks as S3. Hold
    // the permit through body delivery so slow clients cannot pin extra buffers.
    // Fall back only on a missing object. Never hide corruption or a read
    // error behind an older copy. Every path checks the exact live claim below.
    let mut media = state.archive.media(&bound).await;
    for archive in &state.classic {
        let Err(error) = &media else { break };
        if !matches!(
            error.downcast_ref::<object_store::Error>(),
            Some(object_store::Error::NotFound { .. })
        ) {
            break;
        }
        media = archive.media(&bound).await;
    }
    let bytes = media?;
    let size = bytes.len() as u64;
    let detected = mdt_core::preview_mime(&bytes);
    let claim = state
        .database(move |db| db.media_exact(&hash, size, detected.unwrap_or("")))
        .await?;
    let inline = detected.filter(|mime| *mime == claim.mime);
    let body = Body::from_stream(futures_util::stream::unfold(
        (Some(bytes), permit),
        |(bytes, permit)| async move {
            bytes.map(|bytes| (Ok::<_, std::io::Error>(bytes), (None, permit)))
        },
    ));
    let mut response = Response::new(body);
    let headers = response.headers_mut();
    headers.insert(
        axum::http::header::CONTENT_TYPE,
        HeaderValue::from_static(inline.unwrap_or("application/octet-stream")),
    );
    headers.insert(
        axum::http::header::CONTENT_DISPOSITION,
        HeaderValue::from_static(if inline.is_some() {
            "inline"
        } else {
            "attachment"
        }),
    );
    headers.insert(
        axum::http::header::CONTENT_LENGTH,
        HeaderValue::from_str(&size.to_string())?,
    );
    headers.insert(
        axum::http::header::CACHE_CONTROL,
        HeaderValue::from_static("no-store"),
    );
    Ok(response)
}

async fn search(
    State(state): State<Arc<Server>>,
    Json(query): Json<mdt_core::catalog::Query>,
) -> Result<crate::protocol::SearchPage> {
    state
        .config
        .content
        .then_some(())
        .context("Content custody is disabled")?;
    let _permit = state
        .expensive
        .try_acquire()
        .context("Tracker busy; retry shortly")?;
    Ok(Json(state.database(move |db| db.search(query)).await?))
}

async fn ready(State(state): State<Arc<Server>>) -> Response {
    let check = async {
        ensure!(
            !state.draining.load(std::sync::atomic::Ordering::Relaxed),
            "Tracker draining"
        );
        ensure!(
            !state.config.data.join("recovering").exists(),
            "Tracker recovery in progress"
        );
        state.database(|db| db.ready()).await?;
        state.archive.ready().await
    };
    match tokio::time::timeout(std::time::Duration::from_secs(3), check).await {
        Ok(Ok(())) => (StatusCode::OK, Json(json!({"status":"ready"}))).into_response(),
        _ => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({"status":"unavailable"})),
        )
            .into_response(),
    }
}
async fn metrics(State(state): State<Arc<Server>>) -> Response {
    use std::sync::atomic::Ordering::Relaxed;
    let mut text = format!(
        "# TYPE mdt_http_requests_total counter\nmdt_http_requests_total {}\n# TYPE mdt_http_errors_total counter\nmdt_http_errors_total {}\n# TYPE mdt_database_available_jobs gauge\nmdt_database_available_jobs {}\n",
        state.requests.load(Relaxed),
        state.failures.load(Relaxed),
        state.database_jobs.available_permits()
    );
    if state.archive.is_remote()
        && let Ok(used) = state.database(Backend::media_usage).await
    {
        text.push_str(&format!(
            "# TYPE mdt_s3_media_charged_bytes gauge\nmdt_s3_media_charged_bytes {used}\n# TYPE mdt_s3_media_capacity_bytes gauge\nmdt_s3_media_capacity_bytes {}\n",
            state.config.limits.s3_media_bytes
        ));
    }
    if let Some(witness) = &state.witness
        && let Ok((size, signed)) = witness.log.usage()
    {
        text.push_str(&format!(
            "mdt_witness_entries {size}\nmdt_witness_signed_entries {signed}\nmdt_witness_capacity {}\n",
            witness.scope.max_entries
        ));
    }
    (
        [(
            axum::http::header::CONTENT_TYPE,
            "text/plain; version=0.0.4",
        )],
        text,
    )
        .into_response()
}
async fn observe(
    State(state): State<Arc<Server>>,
    request: Request,
    next: axum::middleware::Next,
) -> Response {
    use std::sync::atomic::Ordering::Relaxed;
    state.requests.fetch_add(1, Relaxed);
    if request.uri().path().starts_with("/v1/")
        && (state.draining.load(Relaxed) || state.config.data.join("recovering").exists())
    {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({"error":{"message":"Tracker unavailable"}})),
        )
            .into_response();
    }
    let path = request.uri().path();
    if state
        .config
        .witness
        .as_ref()
        .is_some_and(|scope| scope.only)
        && !matches!(
            path,
            "/health" | "/ready" | "/metrics" | "/v1/info" | "/v1/witness" | "/v1/communities"
        )
        && !path.starts_with("/v1/witness/")
    {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({"error":{"message":"Witness-only tracker"}})),
        )
            .into_response();
    }
    let write = matches!(
        path,
        "/v1/announce"
            | "/v1/accounts/bluesky"
            | "/v1/posts"
            | "/v1/witness"
            | "/v1/circle-mail/put"
    ) && request.method() == axum::http::Method::POST
        || path.starts_with("/v1/media/") && request.method() == axum::http::Method::PUT;
    if write && let Some(expected) = &state.write_token {
        use sha2::Digest;
        let presented = request
            .headers()
            .get(axum::http::header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.strip_prefix("Bearer "))
            .unwrap_or("");
        let left = sha2::Sha256::digest(expected.as_bytes());
        let right = sha2::Sha256::digest(presented.as_bytes());
        if left
            .iter()
            .zip(right)
            .fold(0u8, |difference, (a, b)| difference | (a ^ b))
            != 0
        {
            return (
                StatusCode::UNAUTHORIZED,
                Json(
                    json!({"error":{"message":"Tracker write admission requires a bearer token"}}),
                ),
            )
                .into_response();
        }
    }
    let response = next.run(request).await;
    if response.status().is_client_error() || response.status().is_server_error() {
        state.failures.fetch_add(1, Relaxed);
    }
    response
}
