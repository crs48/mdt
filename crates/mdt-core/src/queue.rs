//! Explicit, ready-directory publication requests. Never watch the signed library.
use crate::{Store, library};
use anyhow::{Context, Result, ensure};
use fs2::FileExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Policy {
    account: String,
    destinations: Vec<String>,
}
pub struct Queue {
    root: PathBuf,
    policy: Policy,
    _lock: File,
}
pub struct Job {
    pub id: String,
    pub file: PathBuf,
    pub key: String,
}

impl Queue {
    pub fn open(store: &Store, account: &str, destinations: &[String]) -> Result<Self> {
        ensure!(
            account == store.identity().public_key(),
            "Watcher account does not match this profile"
        );
        ensure!(
            destinations.len() <= 2
                && destinations
                    .iter()
                    .all(|p| matches!(p.as_str(), "bluesky" | "x")),
            "Invalid watcher destinations"
        );
        let root = store.root().to_owned();
        for dir in [
            "outbox",
            ".mdt/state/watch/working",
            ".mdt/state/watch/claims",
            ".mdt/state/watch/receipts",
            ".mdt/state/watch/processed",
            ".mdt/state/watch/failed",
        ] {
            library::create_directories(&root, Path::new(dir))?;
        }
        let lock_path = library::checked_path(&root, Path::new(".mdt/state/watch/queue.lock"))?;
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(lock_path)?;
        lock.try_lock_exclusive()
            .context("Outbox watcher already running")?;
        let mut destinations = destinations.to_vec();
        destinations.sort();
        destinations.dedup();
        Ok(Self {
            root,
            policy: Policy {
                account: account.into(),
                destinations,
            },
            _lock: lock,
        })
    }
    fn job(&self, id: &str) -> Job {
        let key = format!(
            "outbox:{}",
            hex::encode(Sha256::digest(format!("{}:{id}", self.policy.account)))
        );
        Job {
            id: id.into(),
            file: self
                .root
                .join(".mdt/state/watch/working")
                .join(id)
                .join("post.md"),
            key,
        }
    }
    pub fn jobs(&self) -> Result<Vec<Job>> {
        let mut jobs = Vec::new();
        for area in [".mdt/state/watch/working", "outbox"] {
            let directory = self.root.join(area);
            let mut entries = fs::read_dir(&directory)?
                .take(1001)
                .collect::<std::io::Result<Vec<_>>>()?;
            ensure!(
                entries.len() <= 1000,
                "Outbox exceeds 1000 pending requests"
            );
            entries.sort_by_key(|e| e.file_name());
            for entry in entries {
                if jobs.len() >= 16 {
                    return Ok(jobs);
                }
                let id = entry.file_name().to_string_lossy().into_owned();
                if id.starts_with('.') {
                    continue;
                }
                if area == "outbox" && jobs.iter().any(|job: &Job| job.id == id) {
                    continue;
                }
                ensure!(
                    !id.is_empty()
                        && id.len() <= 64
                        && id
                            .bytes()
                            .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c)),
                    "Invalid outbox request directory"
                );
                let path = library::checked_path(&directory, Path::new(&id))?;
                ensure!(
                    path.symlink_metadata()?.is_dir(),
                    "Outbox request must be a directory"
                );
                let ready = library::checked_path(&path, Path::new(".ready"))?;
                if !ready.exists() {
                    continue;
                }
                library::read_bounded(&ready, 4096)?;
                let claim = library::checked_path(
                    &self.root,
                    &Path::new(".mdt/state/watch/claims").join(format!("{id}.json")),
                )?;
                if claim.exists() {
                    let policy: Policy =
                        serde_json::from_slice(&library::read_bounded(&claim, 4096)?)?;
                    ensure!(
                        policy == self.policy,
                        "Outbox request {id} was claimed with a different account or destination policy"
                    );
                } else {
                    ensure!(
                        area == "outbox",
                        "Working request has no durable publication policy"
                    );
                    library::atomic_write(&claim, &serde_json::to_vec(&self.policy)?, false)?;
                }
                let job = self.job(&id);
                if area == "outbox" {
                    let working = job.file.parent().unwrap();
                    ensure!(!working.exists(), "Request {id} is already being processed");
                    fs::rename(&path, working)?;
                    library::sync_directory(&directory)?;
                    library::sync_directory(working.parent().unwrap())?;
                }
                jobs.push(job);
            }
        }
        Ok(jobs)
    }
    pub fn finish(&self, job: &Job, result: &serde_json::Value, successful: bool) -> Result<()> {
        let receipt = self
            .root
            .join(".mdt/state/watch/receipts")
            .join(format!("{}.json", job.id));
        library::atomic_write(&receipt, &serde_json::to_vec(result)?, true)?;
        let parent = self.root.join(if successful {
            ".mdt/state/watch/processed"
        } else {
            ".mdt/state/watch/failed"
        });
        let destination = parent.join(format!(
            "{}-{}",
            job.id,
            hex::encode(rand::random::<[u8; 8]>())
        ));
        let source = job.file.parent().unwrap();
        fs::rename(source, destination)?;
        library::sync_directory(source.parent().unwrap())?;
        library::sync_directory(&parent)
    }
}
