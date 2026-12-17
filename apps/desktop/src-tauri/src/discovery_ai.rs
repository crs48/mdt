use super::{AppState, CommandResult};
use mdt_vibe::runtime::discovery::{Draft, Provider, Reading};
use tauri::State;

#[tauri::command]
pub(crate) fn discover_provider(state: State<'_, AppState>) -> CommandResult<Provider> {
    state.vibe.discovery_provider().map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) async fn discover_classify(
    state: State<'_, AppState>,
    id: String,
    post_id: String,
    target: Provider,
) -> CommandResult<Reading> {
    state
        .vibe
        .classify_post(&id, &target, &post_id, state.store.identity().public_key())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) async fn discover_draft(
    state: State<'_, AppState>,
    id: String,
    prompt: String,
    target: Provider,
) -> CommandResult<Draft> {
    state
        .vibe
        .draft_feed(&id, &target, &prompt)
        .await
        .map_err(|e| e.to_string())
}
