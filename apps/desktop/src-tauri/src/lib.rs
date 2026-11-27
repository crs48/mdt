use mdt_core::{
    Attachment, Document, FeedCursor, FeedPage, Store,
    store::{Contact, Delivery},
};
use mdt_net::{Node, SyncResult};
use mdt_social::{Progress, Social, SocialSnapshot};
use serde::Serialize;
use std::{collections::HashMap, path::PathBuf, sync::Arc};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::Mutex;

struct AppState {
    store: Arc<Store>,
    node: Mutex<Option<Arc<Node>>>,
    social: Arc<Social>,
}
type CommandResult<T> = Result<T, String>;
async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> anyhow::Result<T> + Send + 'static,
) -> CommandResult<T> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}
#[derive(Serialize)]
struct Snapshot {
    name: String,
    author: String,
    draft: String,
    feed: FeedPage,
    contacts: Vec<Contact>,
    deliveries: Vec<Delivery>,
    media: HashMap<String, String>,
}
#[tauri::command]
async fn snapshot(
    app: AppHandle,
    state: State<'_, AppState>,
    cursor: Option<FeedCursor>,
    following: bool,
) -> CommandResult<Snapshot> {
    let store = state.store.clone();
    blocking(move || {
        let feed = store.feed(cursor, following, None)?;
        let mut media = HashMap::new();
        for attachment in feed.posts.iter().flat_map(|p| &p.metadata.attachments) {
            if store.blobs().available(attachment) {
                let path = store.blobs().path(&attachment.hash)?;
                app.asset_protocol_scope().allow_file(&path)?;
                media.insert(attachment.hash.clone(), path.to_string_lossy().into_owned());
            }
        }
        Ok(Snapshot {
            name: store.name()?,
            author: store.identity().public_key(),
            draft: store.setting("draft")?.unwrap_or_default(),
            contacts: store.follows()?,
            deliveries: store.deliveries()?,
            feed,
            media,
        })
    })
    .await
}
#[tauri::command]
async fn save_setting(state: State<'_, AppState>, key: String, value: String) -> CommandResult<()> {
    let store = state.store.clone();
    blocking(move || store.set_setting(&key, &value)).await
}
#[tauri::command]
async fn publish(
    state: State<'_, AppState>,
    body: String,
    reply_to: Option<String>,
    attachments: Vec<Attachment>,
) -> CommandResult<Published> {
    let resolved = state
        .social
        .http
        .mentions(&body)
        .await
        .map_err(|e| e.to_string())?;
    let store = state.store.clone();
    let post =
        blocking(move || store.publish_with_attachments(resolved.body, reply_to, attachments))
            .await?;
    Ok(Published {
        post,
        unresolved: resolved.unresolved,
    })
}
#[derive(Serialize)]
struct Published {
    post: Document,
    unresolved: Vec<String>,
}

#[tauri::command]
fn social_snapshot(state: State<'_, AppState>) -> CommandResult<SocialSnapshot> {
    state.social.snapshot().map_err(|e| e.to_string())
}
#[tauri::command]
fn configure_x(state: State<'_, AppState>, client_id: String) -> CommandResult<()> {
    state
        .social
        .configure_x(client_id)
        .map_err(|e| e.to_string())
}
#[tauri::command]
async fn connect_social(
    state: State<'_, AppState>,
    platform: String,
    handle: String,
) -> CommandResult<mdt_social::auth::Account> {
    match platform.as_str() {
        "bluesky" => state.social.connect_bluesky(&handle).await,
        "x" => state.social.connect_x().await,
        _ => Err(anyhow::anyhow!("Unknown provider")),
    }
    .map_err(|e| e.to_string())
}
#[tauri::command]
async fn import_history(
    state: State<'_, AppState>,
    platform: String,
    restart: bool,
) -> CommandResult<Progress> {
    state
        .social
        .import_history(&platform, restart)
        .await
        .map_err(|e| e.to_string())
}
#[tauri::command]
async fn import_x_archive(state: State<'_, AppState>, path: PathBuf) -> CommandResult<Progress> {
    state
        .social
        .import_archive(path)
        .await
        .map_err(|e| e.to_string())
}
#[tauri::command]
async fn disconnect_social(state: State<'_, AppState>, platform: String) -> CommandResult<()> {
    state
        .social
        .disconnect(&platform)
        .await
        .map_err(|e| e.to_string())
}
#[tauri::command]
fn cancel_social(state: State<'_, AppState>) {
    state.social.cancel();
}
#[tauri::command]
fn resolve_x_alias(
    state: State<'_, AppState>,
    url: String,
) -> CommandResult<mdt_social::aliases::Resolution> {
    state
        .social
        .resolve_x_alias(&url)
        .map_err(|e| e.to_string())
}
#[tauri::command]
async fn attach(state: State<'_, AppState>, path: PathBuf) -> CommandResult<Attachment> {
    let store = state.store.clone();
    blocking(move || store.blobs().import(&path)).await
}
#[tauri::command]
async fn export_post(state: State<'_, AppState>, id: String, path: PathBuf) -> CommandResult<()> {
    let store = state.store.clone();
    blocking(move || {
        let post = store
            .get(&id)?
            .ok_or_else(|| anyhow::anyhow!("Unknown post"))?;
        std::fs::write(&path, post.to_markdown()?)?;
        if !post.metadata.attachments.is_empty() {
            let directory = path.with_extension("media");
            std::fs::create_dir_all(&directory)?;
            for attachment in &post.metadata.attachments {
                if store.blobs().available(attachment) {
                    std::fs::copy(
                        store.blobs().path(&attachment.hash)?,
                        directory.join(&attachment.hash),
                    )?;
                }
            }
        }
        Ok(())
    })
    .await
}
#[tauri::command]
async fn export_media(
    state: State<'_, AppState>,
    hash: String,
    path: PathBuf,
) -> CommandResult<()> {
    let store = state.store.clone();
    blocking(move || {
        std::fs::copy(store.blobs().path(&hash)?, path)?;
        Ok(())
    })
    .await
}
#[tauri::command]
async fn import_post(state: State<'_, AppState>, path: PathBuf) -> CommandResult<Document> {
    let store = state.store.clone();
    blocking(move || {
        use std::io::Read;
        let mut raw = String::new();
        std::fs::File::open(&path)?
            .take((mdt_core::document::MAX_FILE + 1) as u64)
            .read_to_string(&mut raw)?;
        let post = store.import_document(&raw)?;
        let directory = path.with_extension("media");
        for attachment in &post.metadata.attachments {
            let path = directory.join(&attachment.hash);
            if path.is_file() {
                let mut tmp = store.blobs().temporary()?;
                std::io::copy(
                    &mut std::fs::File::open(path)?.take(attachment.size + 1),
                    &mut tmp,
                )?;
                store.blobs().commit(tmp, attachment)?;
            }
        }
        Ok(post)
    })
    .await
}
#[tauri::command]
async fn follow(
    state: State<'_, AppState>,
    author: String,
    name: String,
    enabled: bool,
) -> CommandResult<()> {
    let store = state.store.clone();
    blocking(move || store.follow(&author, &name, enabled)).await
}
#[tauri::command]
async fn block(state: State<'_, AppState>, author: String) -> CommandResult<()> {
    let store = state.store.clone();
    blocking(move || store.block(&author)).await
}
async fn node(state: &AppState) -> CommandResult<Arc<Node>> {
    let mut node = state.node.lock().await;
    if let Some(node) = node.as_ref() {
        return Ok(node.clone());
    }
    let started = Arc::new(
        Node::start(state.store.clone(), false)
            .await
            .map_err(|e| e.to_string())?,
    );
    *node = Some(started.clone());
    Ok(started)
}
#[tauri::command]
async fn peer_ticket(state: State<'_, AppState>) -> CommandResult<String> {
    node(&state)
        .await?
        .ready_ticket()
        .await
        .map_err(|e| e.to_string())
}
#[tauri::command]
async fn sync_peer(state: State<'_, AppState>, ticket: String) -> CommandResult<SyncResult> {
    node(&state)
        .await?
        .sync(&ticket)
        .await
        .map_err(|e| e.to_string())
}
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let root = std::env::var_os("MDT_PROFILE")
                .map(PathBuf::from)
                .unwrap_or(app.path().app_local_data_dir()?);
            let store = Arc::new(Store::open(&root)?);
            let handle = app.handle().clone();
            let social = Arc::new(Social::open(
                store.clone(),
                Arc::new(move |progress| {
                    let _ = handle.emit("social-progress", progress);
                }),
            )?);
            app.manage(AppState {
                store,
                node: Mutex::new(None),
                social,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            snapshot,
            save_setting,
            publish,
            attach,
            export_post,
            export_media,
            import_post,
            follow,
            block,
            peer_ticket,
            sync_peer,
            social_snapshot,
            configure_x,
            connect_social,
            import_history,
            import_x_archive,
            disconnect_social,
            cancel_social,
            resolve_x_alias
        ])
        .run(tauri::generate_context!())
        .expect("Unable to run MDT");
}
