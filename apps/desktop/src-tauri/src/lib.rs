use mdt_core::{
    Attachment, Document, FeedCursor, FeedPage, Store,
    store::{Contact, Delivery},
};
use mdt_net::{Node, SyncResult};
use serde::Serialize;
use std::{collections::HashMap, path::PathBuf, sync::Arc};
use tauri::{AppHandle, Manager, State};
use tokio::sync::Mutex;

struct AppState {
    store: Arc<Store>,
    node: Mutex<Option<Arc<Node>>>,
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
) -> CommandResult<Document> {
    let store = state.store.clone();
    blocking(move || store.publish_with_attachments(body, reply_to, attachments)).await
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
            app.manage(AppState {
                store,
                node: Mutex::new(None),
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
            sync_peer
        ])
        .run(tauri::generate_context!())
        .expect("Unable to run MDT");
}
