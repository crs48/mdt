use crate::{document::valid_id, identity::private_directory};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};

pub const MAX_BLOB: u64 = 50 * 1024 * 1024;
pub const MAX_MEDIA_PER_POST: u64 = 100 * 1024 * 1024;
const MAX_BLOB_STORE: u64 = 512 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Attachment {
    pub hash: String,
    pub name: String,
    pub mime: String,
    pub size: u64,
}

impl Attachment {
    pub fn validate(&self) -> Result<()> {
        ensure!(valid_id(&self.hash), "Invalid attachment hash");
        ensure!(
            !self.name.is_empty()
                && self.name.len() <= 255
                && !self.name.contains(['/', '\\', '\0', '\r', '\n']),
            "Invalid attachment name"
        );
        ensure!(
            self.mime.len() <= 128
                && self.mime.contains('/')
                && self
                    .mime
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"/-+._".contains(&c)),
            "Invalid attachment MIME type"
        );
        ensure!(self.size <= MAX_BLOB, "Attachment exceeds 50 MiB");
        Ok(())
    }
}

pub struct BlobStore {
    root: PathBuf,
    commit_lock: Mutex<()>,
}

impl BlobStore {
    pub fn open(profile: &Path) -> Result<Self> {
        let root = profile.join("blobs");
        private_directory(&root)?;
        // Downloads are held outside the served directory until their hash verifies.
        private_directory(&profile.join("incoming"))?;
        Ok(Self {
            root,
            commit_lock: Mutex::new(()),
        })
    }
    pub fn path(&self, hash: &str) -> Result<PathBuf> {
        ensure!(valid_id(hash), "Invalid attachment hash");
        Ok(self.root.join(hash))
    }
    pub fn available(&self, attachment: &Attachment) -> bool {
        self.path(&attachment.hash)
            .ok()
            .and_then(|p| p.metadata().ok())
            .is_some_and(|m| m.is_file() && m.len() == attachment.size)
    }
    pub fn temporary(&self) -> Result<tempfile::NamedTempFile> {
        Ok(tempfile::NamedTempFile::new_in(
            self.root.parent().unwrap().join("incoming"),
        )?)
    }

    pub fn import(&self, path: &Path) -> Result<Attachment> {
        let mut input = File::open(path).context("Open attachment")?;
        ensure!(
            input.metadata()?.is_file() && input.metadata()?.len() <= MAX_BLOB,
            "Select a regular file up to 50 MiB"
        );
        let mut tmp = self.temporary()?;
        let mut hasher = Sha256::new();
        let mut size = 0;
        let mut chunk = [0u8; 64 * 1024];
        loop {
            let read = input.read(&mut chunk)?;
            if read == 0 {
                break;
            }
            size += read as u64;
            ensure!(size <= MAX_BLOB, "Attachment exceeds 50 MiB");
            hasher.update(&chunk[..read]);
            tmp.write_all(&chunk[..read])?;
        }
        let attachment = Attachment {
            hash: hex::encode(hasher.finalize()),
            name: path
                .file_name()
                .context("Missing filename")?
                .to_string_lossy()
                .into(),
            mime: mime_guess::from_path(path)
                .first_or_octet_stream()
                .to_string(),
            size,
        };
        attachment.validate()?;
        self.commit(tmp, &attachment)?;
        Ok(attachment)
    }

    /// Verify length and digest from disk before the atomic move into the served store.
    pub fn commit(&self, mut tmp: tempfile::NamedTempFile, attachment: &Attachment) -> Result<()> {
        attachment.validate()?;
        let _guard = self
            .commit_lock
            .lock()
            .map_err(|_| anyhow::anyhow!("Media lock poisoned"))?;
        ensure!(
            tmp.as_file().metadata()?.len() == attachment.size,
            "Media size does not match signed manifest"
        );
        let mut input = File::open(tmp.path())?;
        let mut hasher = Sha256::new();
        let mut chunk = [0u8; 64 * 1024];
        loop {
            let read = input.read(&mut chunk)?;
            if read == 0 {
                break;
            }
            hasher.update(&chunk[..read]);
        }
        ensure!(
            hex::encode(hasher.finalize()) == attachment.hash,
            "Media hash does not match signed manifest"
        );
        if self.available(attachment)
            && crate::portable::verify_media(&self.path(&attachment.hash)?, attachment).is_ok()
        {
            return crate::library::hydrate_media(self.root.parent().unwrap(), attachment);
        }
        let used = std::fs::read_dir(&self.root)?.try_fold(0u64, |n, e| {
            Ok::<_, std::io::Error>(n + e?.metadata()?.len())
        })?;
        ensure!(
            used + attachment.size <= MAX_BLOB_STORE,
            "Local media storage limit reached"
        );
        tmp.flush()?;
        tmp.as_file().sync_all()?;
        tmp.persist(self.path(&attachment.hash)?)
            .map_err(|e| e.error)?;
        crate::library::sync_directory(&self.root)?;
        crate::library::hydrate_media(self.root.parent().unwrap(), attachment)
    }
}
