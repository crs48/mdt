mod communities;
mod files;
use mdt_core::catalog::{Catalog, Query};
use mdt_core::{
    Attachment, FeedCursor, FeedPage, Store,
    store::{Contact, Delivery},
};
use mdt_net::{Node, SyncResult};
use mdt_social::{Progress, Social, SocialSnapshot};
use mdt_vibe::{
    preview::Preview,
    runtime::{Config, Message, Transport, Vibe, Workspace},
};
use serde::Serialize;
use std::{collections::HashMap, path::PathBuf, sync::Arc};
use tauri::{AppHandle, Emitter, Manager, State};

struct AppState {
    store: Arc<Store>,
    agent: Arc<mdt_api::Host>,
    _agent_server: mdt_api::Server,
    vibe: Arc<Vibe>,
    preview: Arc<Preview>,
    social: Arc<Social>,
}
type CommandResult<T> = Result<T, String>;
#[tauri::command]
async fn network_request(
    app: AppHandle,
    state: State<'_, AppState>,
    mut request: mdt_api::Request,
) -> CommandResult<serde_json::Value> {
    let _input = if let mdt_api::Request::SubstackImport {
        archive: Some(path),
        ..
    } = &mut request
    {
        let raw = path.to_string_lossy().into_owned();
        let input = blocking(move || files::input(&app, raw, 2 * 1024 * 1024 * 1024)).await?;
        *path = input.path.clone();
        Some(input)
    } else {
        None
    };
    // Native commands are guarded to the main window; schema remains shared with the CLI.
    state
        .agent
        .call(request)
        .await
        .map_err(|error| format!("{error:#}"))
}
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
    mobile: bool,
    name: String,
    author: String,
    draft: String,
    feed: FeedPage,
    contacts: Vec<Contact>,
    deliveries: Vec<Delivery>,
    media: HashMap<String, String>,
}
#[tauri::command]
async fn publish_question_post(
    state: State<'_, AppState>,
    body: String,
    parent: Option<String>,
    idempotency_key: String,
) -> CommandResult<mdt_core::Document> {
    let store = state.store.clone();
    blocking(move || store.publish_question_post(body, parent, &idempotency_key)).await
}

#[tauri::command]
async fn question_page(
    state: State<'_, AppState>,
    query: mdt_core::questions::QuestionQuery,
) -> CommandResult<mdt_core::questions::QuestionPage> {
    let store = state.store.clone();
    blocking(move || store.question_page(query)).await
}

#[tauri::command]
async fn question_badges(
    state: State<'_, AppState>,
    ids: Vec<String>,
) -> CommandResult<std::collections::BTreeMap<String, mdt_core::questions::Badge>> {
    let store = state.store.clone();
    blocking(move || store.question_badges(&ids)).await
}

#[tauri::command]
async fn sign_poll_report(
    state: State<'_, AppState>,
    question_id: String,
) -> CommandResult<String> {
    let store = state.store.clone();
    blocking(move || store.sign_poll_report(&question_id)).await
}

#[tauri::command]
async fn publish_poll_report(
    state: State<'_, AppState>,
    question_id: String,
    idempotency_key: String,
) -> CommandResult<mdt_core::Document> {
    let store = state.store.clone();
    blocking(move || store.publish_poll_report(&question_id, &idempotency_key)).await
}

#[tauri::command]
async fn verify_poll_report(
    state: State<'_, AppState>,
    question_id: String,
    expected_author: String,
    file: String,
) -> CommandResult<mdt_core::poll_report::VerifiedReport> {
    let store = state.store.clone();
    blocking(move || store.verify_poll_report(&question_id, &expected_author, &file)).await
}

#[tauri::command]
async fn read_poll_report(
    state: State<'_, AppState>,
    question_id: String,
    expected_author: String,
    report_id: String,
) -> CommandResult<mdt_core::poll_report::VerifiedReport> {
    let store = state.store.clone();
    blocking(move || store.read_poll_report(&question_id, &expected_author, &report_id)).await
}

#[tauri::command]
async fn snapshot(
    app: AppHandle,
    state: State<'_, AppState>,
    cursor: Option<FeedCursor>,
    following: bool,
    community: Option<bool>,
) -> CommandResult<Snapshot> {
    let store = state.store.clone();
    blocking(move || {
        let page = |cursor| store.feed(cursor, following, None);
        let feed = if community.unwrap_or(false) && !following {
            store.community_page(cursor, page)?
        } else {
            page(cursor)?
        };
        let mut media = HashMap::new();
        for attachment in feed.posts.iter().flat_map(|p| &p.metadata.attachments) {
            if store.blobs().available(attachment) {
                let path = store.blobs().path(&attachment.hash)?;
                app.asset_protocol_scope().allow_file(&path)?;
                media.insert(attachment.hash.clone(), path.to_string_lossy().into_owned());
            }
        }
        Ok(Snapshot {
            mobile: cfg!(mobile),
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
    destinations: Vec<String>,
    idempotency_key: String,
) -> CommandResult<serde_json::Value> {
    state
        .agent
        .publish(mdt_api::PublishInput {
            body,
            reply_to,
            attachments,
            destinations,
            idempotency_key: Some(idempotency_key),
            resolve_mentions: true,
        })
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn delivery_preview(
    state: State<'_, AppState>,
    body: String,
    attachments: Vec<Attachment>,
    platform: String,
) -> CommandResult<mdt_social::posting::Preview> {
    let resolved = state
        .social
        .http
        .mentions(&body)
        .await
        .map_err(|e| e.to_string())?;
    mdt_social::posting::preview(&resolved.body, &attachments, &platform).map_err(|e| e.to_string())
}
#[tauri::command]
fn social_outbox(
    state: State<'_, AppState>,
) -> CommandResult<Vec<mdt_core::outbox::PendingDelivery>> {
    state.store.social_outbox().map_err(|e| e.to_string())
}
#[tauri::command]
async fn deliver_post(state: State<'_, AppState>, id: String) -> CommandResult<serde_json::Value> {
    state
        .agent
        .deliver_queued(&id)
        .await
        .map_err(|e| e.to_string())
}
#[tauri::command]
async fn retry_delivery(
    state: State<'_, AppState>,
    id: String,
    platform: String,
    retry_uncertain: bool,
) -> CommandResult<mdt_core::outbox::PendingDelivery> {
    state
        .social
        .deliver(&id, &platform, retry_uncertain)
        .await
        .map_err(|e| e.to_string())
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
async fn contacts_status(
    state: State<'_, AppState>,
) -> CommandResult<mdt_social::contacts::Summary> {
    let root = state.store.root().to_path_buf();
    blocking(move || mdt_social::contacts::Contacts::open(&root)?.summary()).await
}
#[tauri::command]
async fn import_contacts(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> CommandResult<mdt_social::contacts::Imported> {
    let input = blocking(move || files::input(&app, path, 10 * 1024 * 1024)).await?;
    let root = state.store.root().to_path_buf();
    blocking(move || {
        use std::io::Read;
        let mut raw = String::new();
        std::fs::File::open(&input.path)?
            .take(10 * 1024 * 1024 + 1)
            .read_to_string(&mut raw)?;
        mdt_social::contacts::Contacts::open(&root)?.import(&raw)
    })
    .await
}
#[tauri::command]
async fn import_connections(
    state: State<'_, AppState>,
    platform: String,
    restart: bool,
) -> CommandResult<Vec<mdt_social::graph::Job>> {
    state
        .social
        .import_connections(&platform, restart)
        .await
        .map_err(|e| e.to_string())
}
#[tauri::command]
async fn import_x_archive(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> CommandResult<Progress> {
    let input = blocking(move || files::input(&app, path, 2 * 1024 * 1024 * 1024)).await?;
    state
        .social
        .import_archive(input.path.clone())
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
async fn attach(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> CommandResult<Attachment> {
    let input = blocking(move || files::input(&app, path, mdt_core::media::MAX_BLOB)).await?;
    let store = state.store.clone();
    blocking(move || store.blobs().import(&input.path)).await
}
#[tauri::command]
async fn export_post(
    state: State<'_, AppState>,
    id: String,
    path: PathBuf,
) -> CommandResult<mdt_core::portable::ExportReport> {
    let store = state.store.clone();
    blocking(move || store.export(&id, &path)).await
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
async fn import_post(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> CommandResult<mdt_core::portable::ImportReport> {
    let input = blocking(move || files::input(&app, path, 2 * 1024 * 1024 * 1024)).await?;
    let store = state.store.clone();
    blocking(move || store.ingest(&input.path)).await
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
    state.agent.node().await.map_err(|e| e.to_string())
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
#[tauri::command]
fn vibe_snapshot(state: State<'_, AppState>) -> CommandResult<mdt_vibe::runtime::Snapshot> {
    state.vibe.snapshot().map_err(|e| e.to_string())
}
#[tauri::command]
fn vibe_configure(app: AppHandle, state: State<'_, AppState>, config: Config) -> CommandResult<()> {
    let previous = state
        .vibe
        .snapshot()
        .map_err(|e| e.to_string())?
        .config
        .include_private;
    let changed = previous != config.include_private;
    state.vibe.configure(config).map_err(|e| e.to_string())?;
    if changed {
        state.preview.clear();
        if let Some(window) = app.get_webview_window("vibe-preview") {
            window.close().map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
#[tauri::command]
async fn vibe_models(state: State<'_, AppState>) -> CommandResult<Vec<String>> {
    state.vibe.models().await.map_err(|e| e.to_string())
}
#[tauri::command]
fn vibe_save_workspace(state: State<'_, AppState>, workspace: Workspace) -> CommandResult<()> {
    state
        .vibe
        .save_workspace(workspace)
        .map_err(|e| e.to_string())
}
#[tauri::command]
async fn vibe_request(
    state: State<'_, AppState>,
    id: String,
    body: String,
    channel: tauri::ipc::Channel<Transport>,
) -> CommandResult<()> {
    state
        .vibe
        .request(&id, &body, |event| {
            channel.send(event)?;
            Ok(())
        })
        .await
        .map_err(|e| e.to_string())
}
#[tauri::command]
fn vibe_cancel(state: State<'_, AppState>, id: String) {
    state.vibe.cancel(&id);
}
#[tauri::command]
async fn vibe_tool(
    state: State<'_, AppState>,
    name: String,
    args: serde_json::Value,
) -> CommandResult<serde_json::Value> {
    let root = state.store.root().to_path_buf();
    let private = state
        .vibe
        .snapshot()
        .map_err(|e| e.to_string())?
        .config
        .include_private;
    blocking(move || mdt_vibe::mcp::call(&Catalog::open(&root)?, &name, args, private)).await
}
#[tauri::command]
async fn vibe_cli_chat(
    state: State<'_, AppState>,
    id: String,
    messages: Vec<Message>,
) -> CommandResult<String> {
    let root = state.store.root().to_path_buf();
    let private = state
        .vibe
        .snapshot()
        .map_err(|e| e.to_string())?
        .config
        .include_private;
    let context=blocking(move ||{let catalog=Catalog::open(&root)?;Ok(serde_json::json!({"scope":"Recent posts stored on this device; not the entire network","stats":catalog.stats(private)?,"recent":catalog.search(Query::default(),private)?}))}).await?;
    state
        .vibe
        .cli_chat(&id, messages, context)
        .await
        .map_err(|e| e.to_string())
}
#[tauri::command]
async fn vibe_open_preview(
    app: AppHandle,
    state: State<'_, AppState>,
    code: String,
) -> CommandResult<()> {
    let private = state
        .vibe
        .snapshot()
        .map_err(|e| e.to_string())?
        .config
        .include_private;
    state
        .preview
        .set(code, private)
        .map_err(|e| e.to_string())?;
    if let Some(window) = app.get_webview_window("vibe-preview") {
        window
            .eval("window.location.reload()")
            .map_err(|e| e.to_string())?;
        window.set_focus().map_err(|e| e.to_string())?;
        return Ok(());
    }
    tauri::WebviewWindowBuilder::new(
        &app,
        "vibe-preview",
        tauri::WebviewUrl::External("mdt-plugin://localhost/view".parse().unwrap()),
    )
    .title("MDT — Vibe preview")
    .inner_size(900.0, 700.0)
    .on_navigation(|url| {
        url.scheme() == "mdt-plugin" && url.host_str() == Some("localhost") && url.path() == "/view"
            || url.scheme() == "http"
                && url.host_str() == Some("mdt-plugin.localhost")
                && url.path() == "/view"
    })
    .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny)
    .build()
    .map_err(|e| e.to_string())?;
    Ok(())
}
#[tauri::command]
async fn vibe_export_view(path: PathBuf, code: String) -> CommandResult<()> {
    blocking(move || {
        anyhow::ensure!(code.len() <= 128 * 1024, "View exceeds 128 KiB");
        std::fs::write(path, code)?;
        Ok(())
    })
    .await
}
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let device = Arc::new(mdt_net::device::DeviceMonitor::default());
    tauri::Builder::default()
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_mdt_device::init(device.clone()))
        .setup(move |app| {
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
            let agent = Arc::new(mdt_api::Host::with_device(
                store.clone(),
                social.clone(),
                false,
                device.clone(),
            )?);
            let server = tauri::async_runtime::block_on(mdt_api::listen(agent.clone()))?;
            app.manage(AppState {
                store,
                social,
                agent,
                _agent_server: server,
                vibe: Arc::new(Vibe::open(&root)?),
                preview: Arc::new(Preview::default()),
            });
            Ok(())
        })
        .register_uri_scheme_protocol("mdt-plugin", |ctx, request| {
            let result = if ctx.webview_label() != "vibe-preview" {
                Err(anyhow::anyhow!("View access denied"))
            } else {
                let state = ctx.app_handle().state::<AppState>();
                state
                    .preview
                    .response(state.store.root(), &request.uri().to_string())
            };
            let (status, kind, bytes) = match result {
                Ok((kind, bytes)) => (200, kind, bytes),
                Err(e) => (
                    400,
                    "application/json",
                    serde_json::to_vec(&serde_json::json!({"error":e.to_string()}))
                        .unwrap_or_default(),
                ),
            };
            tauri::http::Response::builder()
                .status(status)
                .header("Content-Type", kind)
                .header("Content-Security-Policy", mdt_vibe::preview::CSP)
                .header("Access-Control-Allow-Origin", "*")
                .header("Cache-Control", "no-store")
                .header("X-Content-Type-Options", "nosniff")
                .body(bytes)
                .unwrap()
        })
        .invoke_handler({
            let handler: Box<dyn Fn(tauri::ipc::Invoke<tauri::Wry>) -> bool + Send + Sync> =
                Box::new(tauri::generate_handler![
                    snapshot,
                    publish_question_post,
                    question_page,
                    question_badges,
                    sign_poll_report,
                    files::save_poll_report,
                    publish_poll_report,
                    verify_poll_report,
                    read_poll_report,
                    save_setting,
                    publish,
                    network_request,
                    communities::tracker_subscriptions,
                    communities::tracker_discover,
                    communities::tracker_subscribe,
                    communities::tracker_unsubscribe,
                    communities::tracker_refresh,
                    communities::tracker_publish_preview,
                    communities::tracker_publish,
                    files::mobile_export,
                    delivery_preview,
                    social_outbox,
                    deliver_post,
                    retry_delivery,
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
                    import_connections,
                    import_contacts,
                    contacts_status,
                    import_x_archive,
                    disconnect_social,
                    cancel_social,
                    resolve_x_alias,
                    vibe_snapshot,
                    vibe_configure,
                    vibe_models,
                    vibe_save_workspace,
                    vibe_request,
                    vibe_cancel,
                    vibe_tool,
                    vibe_cli_chat,
                    vibe_open_preview,
                    vibe_export_view
                ]);
            move |invoke: tauri::ipc::Invoke<tauri::Wry>| {
                if invoke.message.webview_ref().label() != "main" {
                    invoke
                        .resolver
                        .reject("Views cannot use native app commands");
                    true
                } else {
                    handler(invoke)
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("Unable to run MDT");
}
