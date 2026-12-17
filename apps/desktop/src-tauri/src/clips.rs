//! Private call media stays outside MDT's signed and seeded blob store.
use super::{CommandResult, blocking};
use anyhow::{Context, ensure};
use std::{fs, io::Write, path::PathBuf, process::Command};
use tauri::{
    AppHandle, Manager,
    ipc::{InvokeBody, Request, Response},
};

fn project(app: &AppHandle, id: &str) -> anyhow::Result<PathBuf> {
    ensure!(
        id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()),
        "Invalid recording"
    );
    Ok(app.path().app_local_data_dir()?.join("clips").join(id))
}

#[tauri::command]
pub async fn clip_append(app: AppHandle, request: Request<'_>) -> CommandResult<()> {
    let id = request
        .headers()
        .get("x-recording")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_owned();
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err("Expected media".into());
    };
    let bytes = bytes.clone();
    blocking(move || {
        let dir = project(&app, &id)?;
        fs::create_dir_all(&dir)?;
        fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("source"))?
            .write_all(&bytes)?;
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn clip_render(
    app: AppHandle,
    id: String,
    start: u32,
    end: u32,
    revision: u32,
) -> CommandResult<Response> {
    blocking(move || {
        ensure!(
            end > start && end - start <= 120_000,
            "Choose up to two minutes"
        );
        let dir = project(&app, &id)?;
        let output = dir.join(format!("{revision}.mp4"));
        let binary = ["/opt/homebrew/bin/ffmpeg", "/usr/local/bin/ffmpeg"]
            .into_iter()
            .find(|p| std::path::Path::new(p).is_file())
            .unwrap_or("ffmpeg");
        let result = Command::new(binary)
            .env_remove("CA_API_KEY")
            .args([
                "-nostdin",
                "-v",
                "error",
                "-y",
                "-protocol_whitelist",
                "file",
                "-format_whitelist",
                "matroska,webm,mov,mp4,m4a,3gp,3g2,mj2",
                "-i",
            ])
            .arg(dir.join("source"))
            .args([
                "-ss",
                &(start as f64 / 1000.).to_string(),
                "-t",
                &((end - start) as f64 / 1000.).to_string(),
                "-map",
                "0:v:0",
                "-map",
                "0:a:0",
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-pix_fmt",
                "yuv420p",
                "-maxrate",
                "2M",
                "-bufsize",
                "4M",
                "-c:a",
                "aac",
                "-movflags",
                "+faststart",
            ])
            .arg(&output)
            .output()
            .context("Install FFmpeg with libx264 to render clips")?;
        ensure!(
            result.status.success(),
            "Render failed: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        ensure!(
            fs::metadata(&output)?.len() <= 40 * 1024 * 1024,
            "Choose a shorter selection"
        );
        Ok(Response::new(fs::read(output)?))
    })
    .await
}

#[tauri::command]
pub async fn clip_export(
    app: AppHandle,
    id: String,
    revision: u32,
    path: PathBuf,
) -> CommandResult<()> {
    blocking(move || {
        let source = project(&app, &id)?.join(format!("{revision}.mp4"));
        ensure!(
            path.extension()
                .is_some_and(|v| v.eq_ignore_ascii_case("mp4")),
            "Choose an MP4 destination"
        );
        fs::copy(source, path)?;
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn clip_delete(app: AppHandle, id: String) -> CommandResult<()> {
    blocking(move || {
        let dir = project(&app, &id)?;
        if dir.exists() {
            fs::remove_dir_all(dir)?;
        }
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn clip_list(app: AppHandle) -> CommandResult<Vec<(String, u64)>> {
    blocking(move || {
        let root = app.path().app_local_data_dir()?.join("clips");
        let mut entries = Vec::new();
        if root.exists() {
            for entry in fs::read_dir(root)? {
                let entry = entry?;
                let id = entry.file_name().to_string_lossy().into_owned();
                if !entry.file_type()?.is_dir() || project(&app, &id).is_err() {
                    continue;
                }
                let modified = entry.metadata()?.modified()?;
                entries.push((
                    id,
                    modified.duration_since(std::time::UNIX_EPOCH)?.as_secs(),
                ));
            }
        }
        entries.sort_by_key(|(_, time)| std::cmp::Reverse(*time));
        Ok(entries)
    })
    .await
}
