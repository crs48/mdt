use super::{AppState, CommandResult, blocking};
use chrono::Timelike;
use mdt_core::{AlertPreferences, Alerts, Store};
use std::{sync::Arc, time::Duration};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_notification::NotificationExt;

fn message(batch: &Alerts) -> String {
    [
        (batch.replies, "reply", "replies"),
        (batch.likes, "like", "likes"),
        (batch.quotes, "quote", "quotes"),
        (batch.reposts, "repost", "reposts"),
        (batch.bookmarks, "public bookmark", "public bookmarks"),
    ]
    .into_iter()
    .filter(|(n, _, _)| *n > 0)
    .map(|(n, one, many)| format!("{n} {}", if n == 1 { one } else { many }))
    .collect::<Vec<_>>()
    .join(" · ")
}

fn show(app: &AppHandle, body: String) -> CommandResult<()> {
    app.notification()
        .builder()
        .title("MDT · Activity")
        .body(body)
        .show()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn desktop_alerts(
    app: AppHandle,
    state: State<'_, AppState>,
    enabled: Option<bool>,
    test: Option<bool>,
) -> CommandResult<bool> {
    let store = state.store.clone();
    let active = blocking(move || {
        if let Some(value) = enabled {
            store.enable_alerts(value)?;
        }
        store.alerts_enabled()
    })
    .await?;
    if active && test.unwrap_or(false) {
        show(
            &app,
            "Test notification · Open Activity to see your updates.".into(),
        )?;
    }
    Ok(active)
}

#[tauri::command]
pub async fn alert_preferences(
    state: State<'_, AppState>,
    preferences: Option<AlertPreferences>,
) -> CommandResult<AlertPreferences> {
    let store = state.store.clone();
    blocking(move || {
        if let Some(prefs) = preferences {
            store.save_alert_preferences(&prefs)?;
            return Ok(prefs);
        }
        store.alert_preferences()
    })
    .await
}

pub fn start(app: &AppHandle, store: Arc<Store>) -> anyhow::Result<()> {
    app.plugin(tauri_plugin_notification::init())?;
    let handle = app.clone();
    app.notification().on_action(move |_| {
        if let Some(window) = handle.get_webview_window("main") {
            let _ = window.show();
            let _ = window.unminimize();
            let _ = window.set_focus();
            let _ = window.emit("open-activity", ());
        }
    })?;
    let handle = app.clone();
    // This runs independently of WebView timers and never initiates network traffic.
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(15)).await;
            let Some(window) = handle.get_webview_window("main") else {
                break;
            };
            let profile = store.clone();
            let Ok(Some((batch, prefs))) = blocking(move || {
                let batch = profile.take_alerts()?;
                if batch.count() == 0 || !profile.alerts_enabled()? {
                    return Ok(None);
                }
                Ok(Some((batch, profile.alert_preferences()?)))
            })
            .await
            else {
                continue;
            };
            let _ = window.emit("new-activity", ());
            let now = chrono::Local::now();
            let banners = prefs.banners(
                batch,
                window.is_focused().unwrap_or(false),
                mdt_core::now(),
                (now.hour() * 60 + now.minute()) as u16,
            );
            if banners.count() > 0 {
                let body = if prefs.private_banners {
                    "New activity on your posts".into()
                } else {
                    message(&banners)
                };
                let _ = show(&handle, body);
            }
        }
    });
    Ok(())
}
