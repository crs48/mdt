//! Local Parakeet worker. Audio travels over anonymous pipes, never a socket or file.
use super::CommandResult;
use anyhow::{Context, ensure};
use std::{process::Stdio, time::Duration};
use tauri::ipc::{InvokeBody, Request};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, ChildStdout, Command},
    sync::Mutex,
    time::timeout,
};

const SETUP: &str = "Install local Parakeet with python3 scripts/clip_captions.py --install";
const SCRIPT: &str = include_str!("../../../../scripts/clip_captions.py");
static WORKER: Mutex<Option<Worker>> = Mutex::const_new(None);

struct Worker {
    _child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Worker {
    fn launch() -> anyhow::Result<Self> {
        let root = std::env::home_dir()
            .context(SETUP)?
            .join(".mdt")
            .join("parakeet");
        let python = root.join(if cfg!(windows) {
            "env/Scripts/python.exe"
        } else {
            "env/bin/python"
        });
        ensure!(python.is_file(), "{SETUP}");
        let mut child = Command::new(python)
            .env_remove("CA_API_KEY")
            .args(["-I", "-u", "-c", SCRIPT])
            .current_dir(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .context(SETUP)?;
        Ok(Self {
            input: child.stdin.take().context(SETUP)?,
            output: BufReader::new(child.stdout.take().context(SETUP)?),
            _child: child,
        })
    }

    async fn decode(&mut self, pcm: &[u8]) -> anyhow::Result<String> {
        self.input
            .write_all(&(pcm.len() as u32).to_le_bytes())
            .await?;
        self.input.write_all(pcm).await?;
        self.input.flush().await?;
        let mut line = String::new();
        ensure!(self.output.read_line(&mut line).await? > 0, "{SETUP}");
        Ok(line.trim().to_owned())
    }
}

async fn recognize(pcm: &[u8]) -> CommandResult<String> {
    // One request at a time. Taking ownership ensures cancellation or timeout
    // drops the worker rather than attributing a late reply to another speaker.
    let mut slot = WORKER.lock().await;
    let mut worker = match slot.take() {
        Some(worker) => worker,
        None => Worker::launch().map_err(|e| e.to_string())?,
    };
    let text = timeout(Duration::from_secs(30), worker.decode(pcm))
        .await
        .map_err(|_| "Local captions timed out")?
        .map_err(|e| e.to_string())?;
    *slot = Some(worker);
    Ok(text)
}

#[tauri::command]
pub async fn caption_check() -> CommandResult<()> {
    recognize(&[]).await.map(drop)
}

#[tauri::command]
pub async fn caption_chunk(request: Request<'_>) -> CommandResult<String> {
    let InvokeBody::Raw(pcm) = request.body() else {
        return Err("Expected PCM audio".into());
    };
    // An empty final packet releases the model along with any held samples.
    if pcm.is_empty() {
        WORKER.lock().await.take();
        return Ok(String::new());
    }
    if !pcm.len().is_multiple_of(2) || pcm.len() > 16_000 * 2 * 8 {
        return Err("Expected at most eight seconds of mono PCM16".into());
    }
    recognize(pcm).await
}
