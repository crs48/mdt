//! Durable signed files. SQLite is their query projection, not their only copy.
use crate::{Document, Store, document::MAX_FILE, identity::private_directory};
use anyhow::{Context, Result, ensure};
use chrono::{DateTime, Datelike, Utc};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{Read, Write},
    path::{Component, Path, PathBuf},
};

pub const PUBLIC_ROOT: &str = "library/accounts";
pub const PRIVATE_ROOT: &str = ".mdt/private/imports";
// Includes account/date directories, public/private copies, and eight media files
// per post, so a valid 100k-post store remains rebuildable at its storage limit.
pub const MAX_SCAN_FILES: usize = 5_000_000;

#[derive(Default, Debug, Serialize, Deserialize)]
pub struct Report {
    pub indexed: usize,
    pub public: usize,
    pub missing_media: usize,
    pub invalid: Vec<Issue>,
    pub issues_truncated: bool,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Issue {
    pub path: PathBuf,
    pub error: String,
}
impl Report {
    pub(crate) fn issue(&mut self, path: &Path, error: impl std::fmt::Display) {
        if self.invalid.len() < 1000 {
            self.invalid.push(Issue {
                path: path.into(),
                error: error.to_string(),
            });
        } else {
            self.issues_truncated = true;
        }
    }
}

pub fn relative_path(post: &Document, public: bool) -> PathBuf {
    if let Some((author, root)) = post.like_folder() {
        return Path::new(PUBLIC_ROOT)
            .join(author)
            .join("posts")
            .join(root)
            .join("likes")
            .join(&post.metadata.author)
            .join(format!("{}.mdt", post.id));
    }
    ordinary_path(post, public)
}

pub(crate) fn ordinary_path(post: &Document, public: bool) -> PathBuf {
    let _ = public; // Visibility is private journal state, never encoded in placement.
    let root = Path::new(PUBLIC_ROOT)
        .join(&post.metadata.author)
        .join("posts")
        .join(post.root_id());
    if post.is_withdrawal() {
        root.join("withdrawals").join(format!("{}.mdt", post.id))
    } else {
        root.join(format!("{}.mdt", post.id))
    }
}

/// Retained only for reading old journal locators; new placement has no dates.
pub(crate) fn legacy_path(post: &Document, public: bool) -> PathBuf {
    let date = i64::try_from(post.metadata.created_at)
        .ok()
        .and_then(DateTime::<Utc>::from_timestamp_secs)
        .filter(|d| (1..=9999).contains(&d.year()))
        .map(|d| d.format("%Y/%m/%d").to_string())
        .unwrap_or_else(|| "undated".into());
    PathBuf::from(if public { PUBLIC_ROOT } else { PRIVATE_ROOT })
        .join(&post.metadata.author)
        .join("posts")
        .join(date)
        .join(&post.id)
        .join("post.md")
}

/// No symbolic links are followed within an archive, watched request, or library.
pub fn checked_path(root: &Path, relative: &Path) -> Result<PathBuf> {
    ensure!(
        !relative.as_os_str().is_empty() && !relative.is_absolute(),
        "Expected a relative path"
    );
    let mut current = root.to_path_buf();
    for part in relative.components() {
        let Component::Normal(part) = part else {
            anyhow::bail!("Unsafe relative path")
        };
        ensure!(
            !part.to_string_lossy().contains(['\\', ':']),
            "Unsafe path component"
        );
        current.push(part);
        match fs::symlink_metadata(&current) {
            Ok(meta) => ensure!(
                !meta.file_type().is_symlink(),
                "Symbolic links are not allowed: {}",
                current.display()
            ),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok(current)
}

pub fn read_bounded(path: &Path, limit: usize) -> Result<Vec<u8>> {
    let meta = fs::symlink_metadata(path)?;
    ensure!(
        meta.is_file() && !meta.file_type().is_symlink(),
        "Expected a regular file: {}",
        path.display()
    );
    ensure!(meta.len() <= limit as u64, "File exceeds size limit");
    let mut bytes = Vec::new();
    File::open(path)?
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= limit, "File exceeds size limit");
    Ok(bytes)
}

/// Atomically retain private JSON configuration, including the directory entry.
pub fn write_private_json(
    root: &Path,
    relative: &Path,
    value: &impl Serialize,
    limit: usize,
) -> Result<()> {
    let bytes = serde_json::to_vec(value)?;
    ensure!(bytes.len() <= limit, "Private JSON file exceeds size limit");
    let path = checked_path(root, relative)?;
    if let Some(parent) = relative.parent()
        && !parent.as_os_str().is_empty()
    {
        create_directories(root, parent)?;
    }
    atomic_write(&path, &bytes, true)
}

/// The index supplies a locator; signed source bytes supply the returned document.
pub(crate) fn indexed_document(
    root: &Path,
    db: &rusqlite::Connection,
    cached: &Document,
    expected_id: &str,
) -> Result<Document> {
    ensure!(
        cached.id == expected_id,
        "Cached document ID differs from its index key; rebuild the index"
    );
    let path = indexed_path(root, db, cached)?;
    let post = read_post(&path).with_context(|| {
        format!(
            "Invalid authoritative post {}; restore it or rebuild the index",
            path.display()
        )
    })?;
    ensure!(
        post.id == cached.id,
        "Source file differs from indexed post ID; rebuild the index"
    );
    Ok(post)
}

fn indexed_path(root: &Path, db: &rusqlite::Connection, post: &Document) -> Result<PathBuf> {
    use rusqlite::OptionalExtension;
    let has_paths: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='post_files' AND type='table')",
        [],
        |r| r.get(0),
    )?;
    if has_paths {
        let relative: Option<String> = db
            .query_row(
                "SELECT path FROM post_files WHERE post_id=?",
                [&post.id],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(relative) = relative {
            let relative = Path::new(&relative);
            ensure!(
                relative.starts_with("library") || relative.starts_with(PRIVATE_ROOT),
                "Post locator is outside the retained library"
            );
            return checked_path(root, relative);
        }
    }
    // Existing v1 projections have canonical paths but predate the locator index.
    for public in [true, false] {
        for relative in [
            relative_path(post, public),
            ordinary_path(post, public),
            legacy_path(post, public),
        ] {
            let path = checked_path(root, &relative)?;
            if path.exists() {
                return Ok(path);
            }
        }
    }
    anyhow::bail!("Authoritative post file missing; restore it or rebuild the index")
}

pub fn read_post(path: &Path) -> Result<Document> {
    let data = read_bounded(path, MAX_FILE)?;
    let file = std::str::from_utf8(&data)?;
    if let Some(rest) = file.strip_prefix("+++\nproof_pack = \"") {
        return crate::archive::collection_post(path, rest);
    }
    if file.starts_with("+++\nsignature = ") {
        return Document::from_markdown(file);
    }
    use sha2::{Digest, Sha256};
    let id = hex::encode(Sha256::digest(&data));
    let root = path
        .ancestors()
        .find(|p| p.file_name().is_some_and(|v| v == "library" || v == ".mdt"))
        .and_then(Path::parent)
        .context("Missing detached proof. Use a portable export.")?;
    Document::from_parts(file, crate::archive::load(root, &id)?)
}

pub(crate) fn sync_directory(path: &Path) -> Result<()> {
    #[cfg(unix)]
    File::open(path)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

pub(crate) fn create_directories(root: &Path, relative: &Path) -> Result<PathBuf> {
    checked_path(root, relative)?;
    let mut current = root.to_path_buf();
    for part in relative.components() {
        let parent = current.clone();
        current.push(part);
        if !current.exists() {
            private_directory(&current)?;
            sync_directory(&parent)?;
        }
        ensure!(
            fs::symlink_metadata(&current)?.is_dir(),
            "Expected directory"
        );
    }
    Ok(current)
}

pub(crate) fn atomic_write(path: &Path, bytes: &[u8], replace: bool) -> Result<()> {
    let parent = path.parent().context("File has no parent")?;
    ensure!(
        !path
            .symlink_metadata()
            .is_ok_and(|m| m.file_type().is_symlink()),
        "Refusing symbolic link"
    );
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    tmp.write_all(bytes)?;
    tmp.as_file().sync_all()?;
    if replace {
        tmp.persist(path)?;
    } else {
        tmp.persist_noclobber(path)?;
    }
    sync_directory(parent)
}

pub(crate) fn quarantine_file(root: &Path, path: &Path, label: &str) -> Result<()> {
    checked_path(root, path.strip_prefix(root)?)?;
    let directory = create_directories(root, Path::new(".mdt/quarantine"))?;
    let destination = directory.join(format!(
        "{label}-{}",
        hex::encode(rand::random::<[u8; 8]>())
    ));
    fs::rename(path, destination)?;
    sync_directory(path.parent().unwrap())?;
    sync_directory(&directory)
}

pub(crate) fn install(
    root: &Path,
    db: &rusqlite::Connection,
    post: &Document,
    public: bool,
) -> Result<PathBuf> {
    let relative = relative_path(post, public);
    let path = checked_path(root, &relative)?;
    create_directories(root, relative.parent().unwrap())?;
    if path.exists() {
        ensure!(
            read_post(&path)?.id == post.id,
            "Sealed document changed on disk: {}",
            path.display()
        );
    } else {
        post.verify()?;
        crate::archive::install(root, post)?;
        atomic_write(&path, post.canonical_markdown()?.as_bytes(), false)?;
    }
    materialize_media(root, db, post, &path)?;
    Ok(relative)
}

pub(crate) fn materialize_media(
    root: &Path,
    db: &rusqlite::Connection,
    post: &Document,
    path: &Path,
) -> Result<()> {
    if post.metadata.attachments.is_empty() {
        return Ok(());
    }
    let relative = path.strip_prefix(root)?.parent().unwrap().join("media");
    let directory = create_directories(root, &relative)?;
    for attachment in &post.metadata.attachments {
        if !crate::media::allowed_for(db, &post.id, attachment)? {
            continue;
        }
        let source = checked_path(root, &Path::new("blobs").join(&attachment.hash))?;
        let destination = checked_path(&directory, Path::new(&attachment.hash))?;
        if destination.exists() {
            if crate::portable::verify_media(&destination, attachment).is_ok() {
                continue;
            }
            // Restore only from independently verified bytes; preserve the damaged
            // copy for inspection. This never changes the signed manifest or body.
            crate::portable::verify_media(&source, attachment)?;
            quarantine_file(root, &destination, "media")?;
        }
        if !source.exists() {
            continue;
        }
        // Within this immutable library, share the verified blob inode where the
        // filesystem supports it. Exports always copy so editing an export cannot
        // change the library. Unsupported filesystems fall back to verified copies.
        crate::portable::verify_media(&source, attachment)?;
        match fs::hard_link(&source, &destination) {
            Ok(()) => {
                crate::portable::verify_media(&destination, attachment)?;
                sync_directory(&directory)?;
            }
            Err(_) => crate::portable::copy_verified(&source, &destination, attachment)?,
        }
    }
    Ok(())
}

/// A peer can deliver text before media. Fill retained post directories when the
/// verified blob arrives, without traversing the whole library.
pub(crate) fn hydrate_media(root: &Path, attachment: &crate::Attachment) -> Result<()> {
    let index = root.join("mdt.sqlite");
    if !index.exists() {
        return Ok(());
    }
    let db =
        rusqlite::Connection::open_with_flags(index, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mut stmt = db.prepare("SELECT p.data FROM posts p JOIN attachments a ON a.post_id=p.id WHERE a.hash=? LIMIT 100000")?;
    for row in stmt.query_map([&attachment.hash], |r| r.get::<_, String>(0))? {
        let post: Document = serde_json::from_str(&row?)?;
        let mut paths = std::collections::BTreeSet::new();
        if let Ok(path) = indexed_path(root, &db, &post) {
            paths.insert(path);
        }
        for public in [true, false] {
            paths.insert(checked_path(root, &relative_path(&post, public))?);
        }
        for path in paths {
            if path.exists() {
                let source = read_post(&path)?;
                ensure!(
                    source.id == post.id,
                    "Media source file differs from indexed post"
                );
                materialize_media(root, &db, &source, &path)?;
            }
        }
    }
    Ok(())
}

pub(crate) fn scan(root: &Path, report: &mut Report) -> Result<BTreeMap<String, PathBuf>> {
    let mut found = BTreeMap::new();
    let mut stack = vec![
        checked_path(root, Path::new("library"))?,
        checked_path(root, Path::new(PRIVATE_ROOT))?,
    ];
    let mut visited = 0;
    while let Some(path) = stack.pop() {
        visited += 1;
        ensure!(
            visited <= MAX_SCAN_FILES,
            "Library scan exceeds entry limit"
        );
        let meta = match fs::symlink_metadata(&path) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => {
                report.issue(&path, e);
                continue;
            }
        };
        if meta.file_type().is_symlink() {
            report.issue(&path, "Symbolic link ignored");
            continue;
        }
        if meta.is_dir() {
            for entry in fs::read_dir(&path)? {
                ensure!(
                    visited + stack.len() < MAX_SCAN_FILES,
                    "Library scan exceeds entry limit"
                );
                stack.push(entry?.path());
            }
        } else if meta.is_file() && is_document_candidate(&path, meta.len())? {
            match read_post(&path) {
                Ok(post) => {
                    let canonical = root.join(relative_path(&post, false));
                    if path == canonical || !found.contains_key(&post.id) {
                        ensure!(
                            found.contains_key(&post.id) || found.len() < 100_000,
                            "Library exceeds 100000 retained versions"
                        );
                        found.insert(post.id, path);
                    }
                }
                Err(e) => report.issue(&path, e),
            }
        }
    }
    Ok(found)
}

pub fn is_document_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("mdt"))
}

pub(crate) fn is_document_candidate(path: &Path, size: u64) -> Result<bool> {
    if is_document_path(path) {
        return Ok(true);
    }
    if size < 4 || size > MAX_FILE as u64 {
        return Ok(false);
    }
    let mut prefix = [0; 4];
    File::open(path)?.read_exact(&mut prefix)?;
    Ok(prefix == *b"+++\n" || prefix == *b"---\n")
}

impl Store {
    /// Rebuild in one index transaction so existing WAL readers retain a valid snapshot.
    pub fn rebuild_index(&self) -> Result<Report> {
        let mut db = self.connection()?;
        crate::journal::rebuild(self.root(), &mut db, self.blobs())
    }

    pub fn post_path(&self, id: &str) -> Result<PathBuf> {
        let post = self.get(id)?.context("Post not found")?;
        let db = self.connection()?;
        indexed_path(self.root(), &db, &post)
    }
}
