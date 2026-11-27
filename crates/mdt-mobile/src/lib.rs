use mdt_net::device::DeviceMonitor;
use std::sync::Arc;
use tauri::{
    Runtime,
    plugin::{Builder, TauriPlugin},
};

#[cfg(target_os = "ios")]
tauri::ios_plugin_binding!(init_plugin_mdt_device);

#[cfg(mobile)]
struct Mobile<R: Runtime>(tauri::plugin::PluginHandle<R>);

#[cfg(mobile)]
pub async fn export_file<R: Runtime>(
    app: &tauri::AppHandle<R>,
    path: &std::path::Path,
) -> Result<bool, String> {
    use tauri::Manager;
    app.state::<Mobile<R>>()
        .0
        .run_mobile_plugin_async::<bool>("exportFile", serde_json::json!({"path": path}))
        .await
        .map_err(|error| error.to_string())
}

#[cfg(target_os = "android")]
pub fn file_name<R: Runtime>(app: &tauri::AppHandle<R>, uri: &str) -> Result<String, String> {
    use tauri::Manager;
    app.state::<Mobile<R>>()
        .0
        .run_mobile_plugin::<String>("fileName", serde_json::json!({"uri": uri}))
        .map_err(|error| error.to_string())
}

pub fn init<R: Runtime>(monitor: Arc<DeviceMonitor>) -> TauriPlugin<R> {
    Builder::new("mdt-device")
        .setup(move |_app, _api| {
            #[cfg(mobile)]
            {
                #[cfg(target_os = "android")]
                let handle = _api.register_android_plugin("sh.mdt.device", "DevicePlugin")?;
                #[cfg(target_os = "ios")]
                let handle = _api.register_ios_plugin(init_plugin_mdt_device)?;
                use tauri::Manager;
                _app.manage(Mobile(handle.clone()));
                let channel = tauri::ipc::Channel::<serde_json::Value>::new(move |message| {
                    if let tauri::ipc::InvokeResponseBody::Json(raw) = message
                        && let Ok(conditions) = serde_json::from_str(&raw)
                    {
                        monitor.observe(conditions);
                    }
                    Ok(())
                });
                tauri::async_runtime::spawn(async move {
                    if let Err(error) = handle
                        .run_mobile_plugin_async::<serde_json::Value>(
                            "watch",
                            serde_json::json!({"channel": channel}),
                        )
                        .await
                    {
                        eprintln!(
                            "MDT device monitor unavailable; seeding remains paused: {error}"
                        );
                    }
                });
            }
            #[cfg(not(mobile))]
            let _ = &monitor;
            Ok(())
        })
        .build()
}
