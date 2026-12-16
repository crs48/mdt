//! Private to the main desktop window. Never put cards in the public snapshot,
//! the local agent API, URL preview requests or notification payloads.
use super::{AppState, CommandResult, blocking};
use mdt_core::connect::{ConnectAction, ConnectState};
use serde::Serialize;
use tauri::State;

#[derive(Serialize)]
pub(super) struct Inbox {
    #[serde(flatten)]
    data: ConnectState,
    enabled: bool,
    problem: Option<&'static str>,
}

async fn read(state: &AppState, sync: bool) -> CommandResult<Inbox> {
    let enabled = state.agent.mail_sync_enabled().map_err(|e| e.to_string())?;
    // A failed delivery mustn't hide locally saved invitations or imply that
    // the action wasn't queued. Retrying uses the same signed envelopes.
    let problem = if sync
        && !matches!(
            tokio::time::timeout(
                std::time::Duration::from_secs(12),
                state.agent.sync_circles()
            )
            .await,
            Ok(Ok(()))
        ) {
        Some("Couldn’t reach the private inbox. Check the tracker in Network and retry.")
    } else {
        None
    };
    let store = state.store.clone();
    let data = blocking(move || store.connect_state()).await?;
    Ok(Inbox {
        data,
        enabled,
        problem,
    })
}

#[tauri::command]
pub(super) async fn connect_state(state: State<'_, AppState>, sync: bool) -> CommandResult<Inbox> {
    read(&state, sync).await
}

#[tauri::command]
pub(super) async fn connect_action(
    state: State<'_, AppState>,
    action: ConnectAction,
) -> CommandResult<Inbox> {
    let sending = matches!(action, ConnectAction::Send { .. });
    if let ConnectAction::Send {
        link: Some(link), ..
    } = &action
    {
        let config = state.agent.discovery.config().map_err(|e| e.to_string())?;
        let base = mdt_social::http::public_url(&config.url).map_err(|e| e.to_string())?;
        if !link.starts_with(&format!("{}/#", base.origin().ascii_serialization())) {
            return Err("This invite is for a different tracker.".into());
        }
    }
    let store = state.store.clone();
    let data = blocking(move || store.connect_action(action)).await?;
    let enabled = state.agent.mail_sync_enabled().map_err(|e| e.to_string())?;
    if sending && enabled {
        return read(&state, true).await;
    }
    Ok(Inbox {
        data,
        enabled,
        problem: None,
    })
}

// Never accept a URL from the renderer. Resolve by author at click time so a
// forgotten or blocked contact cannot still be opened from stale UI state.
#[tauri::command]
pub(super) async fn connect_open(
    state: State<'_, AppState>,
    author: String,
    expected: mdt_core::connect::links::Card,
) -> CommandResult<()> {
    let store = state.store.clone();
    blocking(move || {
        let contact = store
            .connect_state()?
            .contacts
            .into_iter()
            .find(|c| c.author == author)
            .ok_or_else(|| anyhow::anyhow!("This contact is no longer available."))?;
        let card = contact.card.normalized()?;
        anyhow::ensure!(
            card == expected,
            "Contact changed. Review their new link first."
        );
        webbrowser::open(&card.link).map_err(|_| anyhow::anyhow!("Couldn’t open your browser."))?;
        Ok(())
    })
    .await
}
