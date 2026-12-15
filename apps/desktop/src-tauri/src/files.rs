//! File pickers return paths on desktop, file URLs on iOS and content URIs on Android.
#[cfg(any(mobile, test))]
use anyhow::Context;
use anyhow::{Result, ensure};
#[cfg(any(target_os = "android", test))]
use std::io::Read;
#[cfg(any(mobile, test))]
use std::path::Path;
use std::path::PathBuf;
use tauri::AppHandle;
use tauri_plugin_fs::FilePath;
#[cfg(target_os = "android")]
use tauri_plugin_fs::FsExt;

pub struct Input {
    pub path: PathBuf,
    _staging: Option<tempfile::TempDir>,
}

pub fn input(app: &AppHandle, raw: String, max_bytes: u64) -> Result<Input> {
    let file: FilePath = raw.parse()?;
    if let Ok(path) = file.clone().into_path() {
        let metadata = std::fs::metadata(&path)?;
        ensure!(
            metadata.is_file() && metadata.len() <= max_bytes,
            "Selected file exceeds the import limit"
        );
        return Ok(Input {
            path,
            _staging: None,
        });
    }
    #[cfg(target_os = "android")]
    {
        use tauri::Manager;
        let name = tauri_plugin_mdt_device::file_name(app, &raw).map_err(anyhow::Error::msg)?;
        let cache = app.path().app_cache_dir()?;
        std::fs::create_dir_all(&cache)?;
        let staging = tempfile::tempdir_in(cache)?;
        let path = staging.path().join(filename(&name)?);
        let reader = app.fs().open(
            file,
            tauri_plugin_fs::OpenOptions {
                read: true,
                ..Default::default()
            },
        )?;
        copy_bounded(reader, std::fs::File::create(&path)?, max_bytes)?;
        return Ok(Input {
            path,
            _staging: Some(staging),
        });
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        anyhow::bail!("Expected a local file selected through the file picker")
    }
}

#[cfg(any(mobile, test))]
pub fn filename(name: &str) -> Result<&str> {
    ensure!(
        !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\', '\0']),
        "Invalid filename"
    );
    ensure!(
        Path::new(name).file_name().context("Missing filename")? == name,
        "Invalid filename"
    );
    Ok(name)
}

#[cfg(any(target_os = "android", test))]
fn copy_bounded(reader: impl Read, mut writer: impl std::io::Write, limit: u64) -> Result<()> {
    let copied = std::io::copy(&mut reader.take(limit + 1), &mut writer)?;
    ensure!(copied <= limit, "Selected file exceeds the import limit");
    Ok(())
}

#[derive(serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[cfg_attr(not(mobile), allow(dead_code))]
pub enum Export {
    Post {
        id: String,
    },
    Media {
        id: String,
        attachment: mdt_core::Attachment,
    },
    View {
        code: String,
    },
}

#[tauri::command]
pub async fn mobile_export(
    app: AppHandle,
    state: tauri::State<'_, super::AppState>,
    content: Export,
) -> super::CommandResult<serde_json::Value> {
    #[cfg(mobile)]
    {
        use tauri::Manager;
        let cache = app.path().app_cache_dir().map_err(|e| e.to_string())?;
        let store = state.store.clone();
        let (staging, path, missing) = super::blocking(move || {
            std::fs::create_dir_all(&cache)?;
            let staging = tempfile::tempdir_in(cache)?;
            let (path, missing) = match content {
                Export::Post { id } => {
                    let path = staging.path().join("mdt-post.zip");
                    let report = store.export(&id, &path)?;
                    (path, report.missing_media)
                }
                Export::Media { id, attachment } => {
                    let path = staging.path().join(filename(&attachment.name)?);
                    std::fs::write(&path, super::checked_media(&store, &id, &attachment)?)?;
                    (path, vec![])
                }
                Export::View { code } => {
                    ensure!(code.len() <= 128 * 1024, "View exceeds 128 KiB");
                    let path = staging.path().join("mdt-view.html");
                    std::fs::write(&path, code)?;
                    (path, vec![])
                }
            };
            Ok((staging, path, missing))
        })
        .await?;
        let saved = tauri_plugin_mdt_device::export_file(&app, &path).await?;
        drop(staging);
        Ok(serde_json::json!({"saved": saved, "missing_media": missing}))
    }
    #[cfg(not(mobile))]
    {
        let _ = (app, state, content);
        Err("Use the desktop save dialog".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_unsafe_provider_names_and_bounds_streams() {
        for name in [
            "",
            ".",
            "..",
            "../photo.png",
            "folder/file",
            "folder\\file",
            "a\0b",
        ] {
            assert!(filename(name).is_err());
        }
        assert_eq!(filename("my photo.png").unwrap(), "my photo.png");
        assert!(copy_bounded(&b"12345"[..], Vec::new(), 4).is_err());
        assert!(copy_bounded(&b"1234"[..], Vec::new(), 4).is_ok());
        let file: FilePath = "file:///tmp/my%20photo.png".parse().unwrap();
        assert_eq!(file.into_path().unwrap(), Path::new("/tmp/my photo.png"));
    }
}
