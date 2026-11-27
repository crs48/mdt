use crate::{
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
use serde_json::{Value, json};
use std::{path::PathBuf, sync::Arc};
use tokio::io::AsyncWriteExt;
use tokio::sync::Semaphore;
use tower_http::{services::ServeDir, set_header::SetResponseHeaderLayer};

pub struct Server {
    pub registry: Registry,
    pub http: mdt_social::http::SafeHttp,
    pub blobs: mdt_core::BlobStore,
    expensive: Semaphore,
    uploads: Semaphore,
    database_jobs: Arc<Semaphore>,
    budget: std::sync::Mutex<(u64, u32)>,
}
impl Server {
    pub fn open(root: &std::path::Path) -> anyhow::Result<Arc<Self>> {
        mdt_core::identity::private_directory(root)?;
        Ok(Arc::new(Self {
            registry: Registry::open(&root.join("tracker.sqlite"))?,
            http: mdt_social::http::SafeHttp::new()?,
            blobs: mdt_core::BlobStore::open(root)?,
            expensive: Semaphore::new(4),
            uploads: Semaphore::new(2),
            database_jobs: Arc::new(Semaphore::new(16)),
            budget: std::sync::Mutex::new((mdt_core::now(), 0)),
        }))
    }
    // Bound the blocking queue as well as the database lock. Cancellation keeps the
    // permit with the actual job, so timed-out clients cannot accumulate hidden work.
    async fn database<T: Send + 'static>(
        self: &Arc<Self>,
        f: impl FnOnce(&Registry) -> anyhow::Result<T> + Send + 'static,
    ) -> anyhow::Result<T> {
        let permit = self
            .database_jobs
            .clone()
            .try_acquire_owned()
            .map_err(|_| anyhow::anyhow!("Tracker database is busy"))?;
        let state = self.clone();
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            f(&state.registry)
        })
        .await?
    }

    fn write_budget(&self) -> anyhow::Result<()> {
        let now = mdt_core::now();
        let mut budget = self
            .budget
            .lock()
            .map_err(|_| anyhow::anyhow!("Tracker busy"))?;
        if now.saturating_sub(budget.0) >= 60 {
            *budget = (now, 0);
        }
        ensure!(
            budget.1 < 120,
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
        let status = if message.contains("not found") {
            StatusCode::NOT_FOUND
        } else if message.contains("capacity") || message.contains("busy") {
            StatusCode::TOO_MANY_REQUESTS
        } else {
            StatusCode::BAD_REQUEST
        };
        (status, Json(json!({"error":{"message":message}}))).into_response()
    }
}
type Result<T> = std::result::Result<Json<T>, Error>;
pub fn router(state: Arc<Server>, web: PathBuf) -> Router {
    let index = web.join("index.html");
    Router::new()
        .route("/health",get(||async {Json(json!({"status":"ok"}))}))
        .route("/v1/info",get(||async {Json(json!({"protocol":"mdt.tracker/1","presence_ttl_seconds":900,"account_ttl_seconds":86400,"private_contact_discovery":false,"x_oauth_configured":false}))}))
        .route("/v1/announce",post(announce))
        .route("/v1/accounts/bluesky",post(link_bluesky))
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
        .layer(SetResponseHeaderLayer::if_not_present(axum::http::header::CONTENT_SECURITY_POLICY,HeaderValue::from_static("default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; media-src 'self'; font-src 'self'; connect-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'")))
        .with_state(state)
}
async fn announce(
    State(state): State<Arc<Server>>,
    Json(value): Json<Announcement>,
) -> Result<Value> {
    state.write_budget()?;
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
    state.write_budget()?;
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
    state.write_budget()?;
    let id = state
        .database(move |db| {
            value.verify(mdt_core::now())?;
            db.cache_document(&value.post)?;
            Ok(value.post.id)
        })
        .await?;
    Ok(Json(json!({"stored":true,"id":id})))
}
async fn read_post(
    State(state): State<Arc<Server>>,
    Path(id): Path<String>,
) -> Result<mdt_core::Document> {
    Ok(Json(state.database(move |db| db.document(&id)).await?))
}

async fn upload_media(
    State(state): State<Arc<Server>>,
    Path(hash): Path<String>,
    request: Request,
) -> Result<Value> {
    state.write_budget()?;
    let permit = state
        .uploads
        .try_acquire()
        .map_err(|_| anyhow::anyhow!("Tracker upload capacity reached"))?;
    let media_hash = hash.clone();
    let attachment = state.database(move |db| db.media(&media_hash)).await?;
    if state.blobs.available(&attachment) {
        return Ok(Json(json!({"stored":true,"hash":hash})));
    }
    let temp = state.blobs.temporary()?;
    let mut file = tokio::fs::File::from_std(temp.as_file().try_clone()?);
    let mut body = request.into_body();
    let mut received = 0u64;
    tokio::time::timeout(std::time::Duration::from_secs(90), async {
        while let Some(frame) = body.frame().await {
            if let Ok(bytes) = frame?.into_data() {
                received += bytes.len() as u64;
                ensure!(received <= attachment.size, "Media exceeds signed size");
                file.write_all(&bytes).await?;
            }
        }
        file.flush().await?;
        Ok::<_, anyhow::Error>(())
    })
    .await
    .context("Media upload timed out")??;
    (received == attachment.size)
        .then_some(())
        .context("Incomplete media upload")?;
    drop(file);
    let storage = state.clone();
    tokio::task::spawn_blocking(move || storage.blobs.commit(temp, &attachment)).await??;
    drop(permit);
    Ok(Json(json!({"stored":true,"hash":hash})))
}

async fn read_media(
    State(state): State<Arc<Server>>,
    Path(hash): Path<String>,
) -> std::result::Result<Response, Error> {
    let media_hash = hash.clone();
    let attachment = state.database(move |db| db.media(&media_hash)).await?;
    state
        .blobs
        .available(&attachment)
        .then_some(())
        .context("Public attachment not found")?;
    let file = tokio::fs::File::open(state.blobs.path(&hash)?).await?;
    let safe_inline = matches!(
        attachment.mime.as_str(),
        "image/jpeg" | "image/png" | "image/webp" | "image/gif" | "video/mp4"
    );
    let mut response = Response::new(Body::from_stream(tokio_util::io::ReaderStream::new(file)));
    let headers = response.headers_mut();
    headers.insert(
        axum::http::header::CONTENT_TYPE,
        HeaderValue::from_str(if safe_inline {
            &attachment.mime
        } else {
            "application/octet-stream"
        })?,
    );
    headers.insert(
        axum::http::header::CONTENT_DISPOSITION,
        HeaderValue::from_static(if safe_inline { "inline" } else { "attachment" }),
    );
    headers.insert(
        axum::http::header::CONTENT_LENGTH,
        HeaderValue::from_str(&attachment.size.to_string())?,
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
    let _permit = state
        .expensive
        .try_acquire()
        .context("Tracker busy; retry shortly")?;
    Ok(Json(state.database(move |db| db.search(query)).await?))
}
