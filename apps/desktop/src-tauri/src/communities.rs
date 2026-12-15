use super::{AppState, CommandResult, blocking};
use mdt_tracker::communities::{self, Community, Publication, Refresh};
use tauri::State;

#[tauri::command]
pub(super) async fn tracker_subscriptions(
    state: State<'_, AppState>,
) -> CommandResult<Vec<Community>> {
    let store = state.store.clone();
    blocking(move || communities::list(&store)).await
}

#[tauri::command]
pub(super) async fn tracker_discover(origin: String) -> CommandResult<Vec<Community>> {
    communities::discover(&origin)
        .await
        .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
pub(super) async fn tracker_subscribe(
    state: State<'_, AppState>,
    origin: String,
    community: String,
    key: String,
) -> CommandResult<Community> {
    communities::subscribe(&state.store, &origin, &community, &key)
        .await
        .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
pub(super) async fn tracker_unsubscribe(
    state: State<'_, AppState>,
    origin: String,
    community: String,
) -> CommandResult<bool> {
    let store = state.store.clone();
    blocking(move || communities::unsubscribe(&store, &origin, &community)).await
}

#[tauri::command]
pub(super) async fn tracker_refresh(
    state: State<'_, AppState>,
    origin: String,
    community: String,
) -> CommandResult<Refresh> {
    communities::refresh(&state.store, &origin, &community)
        .await
        .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
pub(super) async fn tracker_publish_preview(
    state: State<'_, AppState>,
    id: String,
) -> CommandResult<mdt_core::Document> {
    let store = state.store.clone();
    blocking(move || store.approved_public_post(&id)).await
}

#[tauri::command]
pub(super) async fn tracker_publish(
    state: State<'_, AppState>,
    origin: String,
    community: String,
    id: String,
) -> CommandResult<Publication> {
    communities::publish(&state.store, &origin, &community, &id)
        .await
        .map_err(|error| format!("{error:#}"))
}
