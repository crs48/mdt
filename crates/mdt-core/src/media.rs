use crate::{document::valid_id, identity::private_directory};
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OptionalExtension, params};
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
pub(crate) const MAX_BLOB_STORE: u64 = 512 * 1024 * 1024;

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
            .and_then(|p| p.symlink_metadata().ok())
            .is_some_and(|m| m.is_file() && m.len() == attachment.size)
    }
    pub fn temporary(&self) -> Result<tempfile::NamedTempFile> {
        Ok(tempfile::NamedTempFile::new_in(
            self.root.parent().unwrap().join("incoming"),
        )?)
    }

    pub fn import(&self, path: &Path) -> Result<Attachment> {
        let input = File::open(path).context("Open attachment")?;
        ensure!(
            input.metadata()?.is_file() && input.metadata()?.len() <= MAX_BLOB,
            "Select a regular file up to 50 MiB"
        );
        self.import_reader(path, input)
    }

    /// Hash and retain a prepared copy without caching the original file.
    pub fn import_bytes(&self, name: &str, bytes: &[u8]) -> Result<Attachment> {
        self.import_reader(Path::new(name), bytes)
    }

    fn import_reader(&self, path: &Path, mut input: impl Read) -> Result<Attachment> {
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

    pub(crate) fn used_bytes(&self, skip: Option<&str>) -> Result<u64> {
        Ok(std::fs::read_dir(&self.root)?.try_fold(0u64, |n, entry| {
            let entry = entry?;
            if skip.is_some_and(|hash| entry.file_name() == hash) {
                return Ok::<_, std::io::Error>(n);
            }
            Ok(n + entry.metadata()?.len())
        })?)
    }

    /// Save local bytes. Importing a file never authorizes public redistribution.
    pub fn commit(&self, tmp: tempfile::NamedTempFile, attachment: &Attachment) -> Result<()> {
        self.persist(tmp, attachment)?;
        crate::library::hydrate_media(self.root.parent().unwrap(), attachment)
    }

    /// Always verify the actual incoming bytes, even for a local cache hit.
    pub(crate) fn persist(
        &self,
        mut tmp: tempfile::NamedTempFile,
        attachment: &Attachment,
    ) -> Result<()> {
        attachment.validate()?;
        let _guard = self
            .commit_lock
            .lock()
            .map_err(|_| anyhow::anyhow!("Media lock poisoned"))?;
        crate::portable::verify_media(tmp.path(), attachment)?;
        if self.available(attachment)
            && crate::portable::verify_media(&self.path(&attachment.hash)?, attachment).is_ok()
        {
            return Ok(());
        }
        // A replacement of a damaged cache entry also fits at the quota limit.
        let used = self.used_bytes(Some(&attachment.hash))?;
        ensure!(
            used + attachment.size <= MAX_BLOB_STORE,
            "Local media storage limit reached"
        );
        tmp.flush()?;
        tmp.as_file().sync_all()?;
        tmp.persist(self.path(&attachment.hash)?)
            .map_err(|e| e.error)?;
        crate::library::sync_directory(&self.root)
    }
}

pub(crate) fn record_public(db: &Connection, attachment: &Attachment) -> Result<()> {
    db.execute(
        "INSERT OR IGNORE INTO public_media(hash,size) VALUES(?,?)",
        params![attachment.hash, attachment.size as i64],
    )?;
    Ok(())
}

pub(crate) fn public_size(db: &Connection, hash: &str) -> Result<Option<i64>> {
    Ok(db
        .query_row("SELECT size FROM public_media WHERE hash=?", [hash], |r| {
            r.get(0)
        })
        .optional()?)
}

pub(crate) fn is_public(db: &Connection, attachment: &Attachment) -> Result<bool> {
    Ok(public_size(db, &attachment.hash)? == Some(attachment.size as i64))
}

/// Private local imports may use the local cache. A public document can only
/// use bytes independently received from the network or published here.
pub(crate) fn allowed_for(db: &Connection, id: &str, attachment: &Attachment) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(
            SELECT 1 FROM attachments a WHERE a.post_id=?1 AND a.hash=?2
            AND json_extract(a.manifest,'$.size')=?3
            AND (NOT EXISTS(SELECT 1 FROM public_log WHERE post_id=?1)
              OR EXISTS(SELECT 1 FROM public_media WHERE hash=?2 AND size=?3))
        )",
        params![id, attachment.hash, attachment.size as i64],
        |r| r.get(0),
    )?)
}

impl crate::Store {
    pub fn media_available_for(&self, id: &str, attachment: &Attachment) -> Result<bool> {
        let db = self.connection()?;
        Ok(allowed_for(&db, id, attachment)? && self.blobs().available(attachment))
    }

    /// An explicit fetch can skip a download only if the public bytes still
    /// verify. Release the index lock before hashing the requested file.
    pub fn public_media_available(&self, attachment: &Attachment) -> Result<bool> {
        let db = self.connection()?;
        if !is_public(&db, attachment)? {
            return Ok(false);
        }
        drop(db);
        let path = self.blobs().path(&attachment.hash)?;
        Ok(crate::portable::verify_media(&path, attachment).is_ok())
    }

    /// A public receipt attests to a complete independent transfer. A signed
    /// reference, filename, or already cached draft is insufficient.
    pub fn receive_public_media(
        &self,
        tmp: tempfile::NamedTempFile,
        attachment: &Attachment,
    ) -> Result<()> {
        attachment.validate()?;
        self.write(|db| {
            ensure!(
                self.active_attachment(db, &attachment.hash, attachment.size as i64)?
                    .is_some(),
                "No active public post references this media"
            );
            self.blobs().persist(tmp, attachment)?;
            record_public(db, attachment)
        })?;
        crate::library::hydrate_media(self.root(), attachment)
    }
}
