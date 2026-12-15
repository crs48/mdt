//! Cooperative hints, not a credit ledger or permission to serve private data.
use anyhow::{Result, ensure};
use fs2::FileExt;
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::Mutex,
};

pub const ALPN: &[u8] = b"mdt/selection/1";
pub const MAX_CANDIDATES: usize = 8;
pub const CONCURRENCY: usize = 2;
const PRIOR: u64 = 64 * 1024;
const MAX_COUNTER: u64 = i64::MAX as u64;

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Traffic {
    pub uploaded_bytes: u64,
    pub downloaded_bytes: u64,
}
impl Traffic {
    fn plus(self, other: Self) -> Self {
        Self {
            uploaded_bytes: self
                .uploaded_bytes
                .saturating_add(other.uploaded_bytes)
                .min(MAX_COUNTER),
            downloaded_bytes: self
                .downloaded_bytes
                .saturating_add(other.downloaded_bytes)
                .min(MAX_COUNTER),
        }
    }
    pub fn ratio_milli(self) -> u16 {
        (((self.uploaded_bytes as f64 + PRIOR as f64)
            / (self.downloaded_bytes as f64 + PRIOR as f64))
            .clamp(0.25, 4.)
            * 1000.)
            .round() as u16
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Checkpoint {
    format: String,
    traffic: Traffic,
}
impl Default for Checkpoint {
    fn default() -> Self {
        Self {
            format: "mdt.traffic.v1".into(),
            traffic: Traffic::default(),
        }
    }
}
struct State {
    total: Traffic,
    pending: Traffic,
    checkpoint_error: Option<String>,
}
pub(crate) struct Accounting {
    directory: PathBuf,
    state: Mutex<State>,
    checkpoint: Mutex<()>,
}

#[derive(Debug, Serialize)]
pub struct Status {
    #[serde(flatten)]
    pub traffic: Traffic,
    pub ratio: Option<f64>,
    pub selection_ratio_milli: u16,
    pub checkpoint_error: Option<String>,
}

/// Read a profile's last checkpoint without starting a peer endpoint.
pub fn saved_status(root: &Path) -> Result<Status> {
    Ok(Accounting::open(root)?.status())
}

impl Accounting {
    pub fn open(root: &Path) -> Result<Self> {
        let directory = mdt_core::library::checked_path(root, Path::new(".mdt/private/network"))?;
        mdt_core::identity::private_directory(&directory)?;
        let _lock = Self::lock(&directory)?;
        let total = Self::read(&directory)?.traffic;
        Ok(Self {
            directory: directory.clone(),
            state: Mutex::new(State {
                total,
                pending: Traffic::default(),
                checkpoint_error: None,
            }),
            checkpoint: Mutex::new(()),
        })
    }
    fn lock(directory: &Path) -> Result<std::fs::File> {
        let path = mdt_core::library::checked_path(directory, Path::new("traffic.lock"))?;
        let mut options = std::fs::OpenOptions::new();
        options.create(true).truncate(false).read(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let file = options.open(path)?;
        file.lock_exclusive()?;
        Ok(file)
    }
    fn read(directory: &Path) -> Result<Checkpoint> {
        let value: Checkpoint =
            mdt_core::settings::load(directory, "traffic", Checkpoint::default)?;
        ensure!(
            value.format == "mdt.traffic.v1",
            "Unsupported traffic checkpoint"
        );
        ensure!(
            value.traffic.uploaded_bytes <= MAX_COUNTER
                && value.traffic.downloaded_bytes <= MAX_COUNTER,
            "Invalid traffic counters"
        );
        Ok(value)
    }
    pub fn upload(&self, bytes: u64) {
        self.add(Traffic {
            uploaded_bytes: bytes,
            ..Traffic::default()
        });
    }
    pub fn download(&self, bytes: u64) {
        self.add(Traffic {
            downloaded_bytes: bytes,
            ..Traffic::default()
        });
    }
    fn add(&self, delta: Traffic) {
        let mut state = self.state.lock().unwrap();
        state.total = state.total.plus(delta);
        state.pending = state.pending.plus(delta);
    }
    pub fn status(&self) -> Status {
        let state = self.state.lock().unwrap();
        Status {
            traffic: state.total,
            ratio: (state.total.downloaded_bytes > 0)
                .then(|| state.total.uploaded_bytes as f64 / state.total.downloaded_bytes as f64),
            selection_ratio_milli: state.total.ratio_milli(),
            checkpoint_error: state.checkpoint_error.clone(),
        }
    }
    // Merge deltas under a file lock, including when two processes share a profile.
    // Call on a blocking worker, never once per packet or document.
    pub fn flush(&self) -> Result<()> {
        let _checkpoint = self.checkpoint.lock().unwrap();
        let pending = {
            let mut state = self.state.lock().unwrap();
            std::mem::take(&mut state.pending)
        };
        if pending.uploaded_bytes == 0 && pending.downloaded_bytes == 0 {
            return Ok(());
        }
        let result = (|| {
            let _lock = Self::lock(&self.directory)?;
            let mut current = Self::read(&self.directory)?;
            current.traffic = current.traffic.plus(pending);
            mdt_core::settings::save(&self.directory, "traffic", &current)?;
            Ok(current.traffic)
        })();
        // File locks and fsync never hold the hot accounting mutex. Include
        // arrivals during the checkpoint, or restore its delta on failure.
        let mut state = self.state.lock().unwrap();
        match &result {
            Ok(total) => state.total = total.plus(state.pending),
            Err(_) => state.pending = pending.plus(state.pending),
        }
        state.checkpoint_error = result.as_ref().err().map(|e: &anyhow::Error| e.to_string());
        result.map(|_| ())
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Hint {
    pub has_post: bool,
    pub ratio_milli: u16,
    pub dedicated: bool,
}

/// Lower is better. Fairness can alter latency cost by at most 30% in either
/// direction; even a fabricated zero ratio cannot make a distant peer "local".
pub fn score(latency_ms: f64, ratio_milli: Option<u16>, dedicated: bool) -> f64 {
    let ratio = f64::from(ratio_milli.unwrap_or(1000)).clamp(250., 4000.) / 1000.;
    let fairness = 1. + 0.15 * ratio.log2().min(if dedicated { 0. } else { 2. });
    (latency_ms.max(1.) + 5.) * fairness
}

#[derive(Debug, Clone, Serialize)]
pub struct Candidate {
    pub endpoint: String,
    pub latency_ms: Option<u32>,
    pub ratio_milli: Option<u16>,
    pub dedicated: bool,
    pub score: f64,
}
#[derive(Debug, Default, Serialize)]
pub struct Report {
    pub candidates: Vec<Candidate>,
    pub document_peer: Option<String>,
    pub media_peers: Vec<String>,
}
pub struct Fetch {
    pub post: mdt_core::Document,
    pub media_received: usize,
    pub selection: Report,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fairness_is_bounded_and_never_excludes_high_ratio_sources() {
        assert!(score(20., Some(500), false) < score(20., Some(2000), false));
        assert!(score(10., Some(4000), false) < score(60., Some(0), false));
        assert_eq!(score(20., Some(4000), true), score(20., None, false));
        assert!(score(20., Some(u16::MAX), false).is_finite());
        assert_eq!(score(20., Some(0), false), score(20., Some(250), false));
    }
    #[test]
    fn new_peers_start_neutral_and_payload_changes_opportunity() {
        assert_eq!(Traffic::default().ratio_milli(), 1000);
        assert!(
            Traffic {
                uploaded_bytes: 1000,
                downloaded_bytes: 100_000
            }
            .ratio_milli()
                < 1000
        );
        assert!(
            Traffic {
                uploaded_bytes: 100_000,
                downloaded_bytes: 1000
            }
            .ratio_milli()
                > 1000
        );
    }
    #[test]
    fn checkpoints_merge_concurrent_instances_and_survive_restart() {
        let root = tempfile::tempdir().unwrap();
        let first = Accounting::open(root.path()).unwrap();
        let second = Accounting::open(root.path()).unwrap();
        first.upload(200);
        second.download(100);
        first.flush().unwrap();
        second.flush().unwrap();
        let restored = saved_status(root.path()).unwrap();
        assert_eq!(restored.traffic.uploaded_bytes, 200);
        assert_eq!(restored.traffic.downloaded_bytes, 100);
        assert_eq!(restored.ratio, Some(2.));
        first.download(1);
        first.flush().unwrap();
        assert_eq!(first.status().traffic.downloaded_bytes, 101);
    }

    #[test]
    fn a_waiting_checkpoint_does_not_block_live_transfer_counters() {
        let root = tempfile::tempdir().unwrap();
        let accounting = std::sync::Arc::new(Accounting::open(root.path()).unwrap());
        accounting.upload(100);
        let lock = Accounting::lock(&accounting.directory).unwrap();
        let worker = accounting.clone();
        let checkpoint = std::thread::spawn(move || worker.flush());
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        let captured = loop {
            if accounting
                .state
                .try_lock()
                .is_ok_and(|state| state.pending.uploaded_bytes == 0)
            {
                break true;
            }
            if std::time::Instant::now() >= deadline {
                break false;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        };
        if captured {
            accounting.download(7);
        }
        drop(lock);
        checkpoint.join().unwrap().unwrap();
        assert!(
            captured,
            "checkpoint held the hot counter lock while waiting for disk"
        );
        accounting.flush().unwrap();
        let restored = Accounting::open(root.path()).unwrap().status();
        assert_eq!(restored.traffic.uploaded_bytes, 100);
        assert_eq!(restored.traffic.downloaded_bytes, 7);
    }

    #[test]
    fn failed_checkpoint_retains_pending_bytes_for_retry() {
        let root = tempfile::tempdir().unwrap();
        let accounting = Accounting::open(root.path()).unwrap();
        accounting.upload(100);
        let file = accounting.directory.join("traffic.toml");
        let backup = accounting.directory.join("fixture.backup");
        std::fs::rename(&file, &backup).unwrap();
        std::fs::create_dir(&file).unwrap();
        assert!(accounting.flush().is_err());
        assert!(accounting.status().checkpoint_error.is_some());
        accounting.download(7);
        std::fs::remove_dir(&file).unwrap();
        std::fs::rename(&backup, &file).unwrap();
        accounting.flush().unwrap();
        assert!(accounting.status().checkpoint_error.is_none());
        let restored = Accounting::open(root.path()).unwrap().status();
        assert_eq!(restored.traffic.uploaded_bytes, 100);
        assert_eq!(restored.traffic.downloaded_bytes, 7);
    }
}
