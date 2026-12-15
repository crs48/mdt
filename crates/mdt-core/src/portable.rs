//! Bounded portable post IO. Importing a document never publishes it.
use crate::{Attachment, BlobStore, Document, Store, library};
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

const MAX_BUNDLE: u64 =
    crate::media::MAX_MEDIA_PER_POST + crate::document::MAX_FILE as u64 + 128 * 1024;

#[derive(Serialize)]
pub struct ExportReport {
    pub id: String,
    pub path: PathBuf,
    pub missing_media: Vec<String>,
}
#[derive(Serialize)]
pub struct ImportReport {
    pub post: Document,
    pub availability: &'static str,
    pub missing_media: Vec<String>,
    pub signature_verified: bool,
}

pub struct Loaded {
    pub post: Document,
    pub path: PathBuf,
    _temporary: Option<tempfile::TempDir>,
}

fn is_bundle(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "zip")
}

/// ZIP 6 indexes entries by name. Inspect the bounded central directory first so
/// duplicate names cannot disappear in that map. ZIP64/multipart are unnecessary
/// for MDT's <=100 MiB, <=33-file single-post bundles and are deliberately rejected.
fn zip_member_count(file: &mut File) -> Result<usize> {
    let len = file.metadata()?.len();
    ensure!(
        (22..=MAX_BUNDLE).contains(&len),
        "Bundle size exceeds limit or is invalid"
    );
    let tail_len = len.min(65557) as usize;
    file.seek(SeekFrom::End(-(tail_len as i64)))?;
    let mut tail = vec![0; tail_len];
    file.read_exact(&mut tail)?;
    let pos = (0..=tail.len() - 22)
        .rev()
        .find(|&i| {
            tail[i..i + 4] == *b"PK\x05\x06"
                && i + 22 + u16::from_le_bytes([tail[i + 20], tail[i + 21]]) as usize == tail.len()
        })
        .context("Missing ZIP directory")?;
    let u16_at = |i| u16::from_le_bytes([tail[pos + i], tail[pos + i + 1]]);
    let u32_at = |i| u32::from_le_bytes(tail[pos + i..pos + i + 4].try_into().unwrap());
    let count = u16_at(10) as usize;
    ensure!(
        u16_at(4) == 0
            && u16_at(6) == 0
            && u16_at(8) as usize == count
            && (1..=crate::document::MAX_ATTACHMENTS + 2).contains(&count),
        "Unsupported ZIP64/multipart or too many bundle entries"
    );
    let size = u32_at(12) as usize;
    let offset = u32_at(16) as u64;
    ensure!(
        size <= 64 * 1024 && offset + size as u64 == len - tail_len as u64 + pos as u64,
        "Invalid bundle directory bounds"
    );
    file.seek(SeekFrom::Start(offset))?;
    let mut bytes = vec![0; size];
    file.read_exact(&mut bytes)?;
    let mut cursor = 0;
    let mut names = BTreeSet::new();
    for _ in 0..count {
        ensure!(
            cursor + 46 <= bytes.len() && bytes[cursor..cursor + 4] == *b"PK\x01\x02",
            "Invalid bundle directory entry"
        );
        let field = |i| u16::from_le_bytes([bytes[cursor + i], bytes[cursor + i + 1]]) as usize;
        let name_len = field(28);
        let extra = field(30);
        let comment = field(32);
        let end = cursor + 46 + name_len + extra + comment;
        ensure!(end <= bytes.len(), "Truncated bundle directory");
        let name = std::str::from_utf8(&bytes[cursor + 46..cursor + 46 + name_len])?;
        ensure!(names.insert(name.to_owned()), "Duplicate bundle member");
        ensure!(
            name == "post.md"
                || name == "media/"
                || name
                    .strip_prefix("media/")
                    .is_some_and(crate::document::valid_id),
            "Unexpected or unsafe bundle member: {name}"
        );
        cursor = end;
    }
    ensure!(cursor == bytes.len(), "Unexpected ZIP directory data");
    file.seek(SeekFrom::Start(0))?;
    Ok(count)
}

pub fn load(path: &Path) -> Result<Loaded> {
    if !is_bundle(path) {
        let path = if path.is_dir() {
            path.file_name()
                .and_then(|name| name.to_str())
                .filter(|name| crate::document::valid_id(name))
                .map(|id| path.join(format!("{id}.mdt")))
                .filter(|file| file.exists())
                .unwrap_or_else(|| {
                    if path.join("post.mdt").exists() {
                        path.join("post.mdt")
                    } else {
                        path.join("post.md")
                    }
                })
        } else {
            path.to_owned()
        };
        return Ok(Loaded {
            post: library::read_post(&path)?,
            path,
            _temporary: None,
        });
    }
    let meta = path.symlink_metadata()?;
    ensure!(
        meta.is_file() && !meta.file_type().is_symlink(),
        "Expected a regular bundle file"
    );
    let mut file = File::open(path)?;
    let count = zip_member_count(&mut file)?;
    let mut archive = zip::ZipArchive::new(file)?;
    ensure!(
        archive.len() == count && !archive.has_overlapping_files()?,
        "Ambiguous bundle members"
    );
    let temp = tempfile::tempdir()?;
    let mut total = 0;
    for i in 0..archive.len() {
        let mut member = archive.by_index(i)?;
        let name = member.name()?.into_owned();
        let kind = member.unix_mode().unwrap_or(0) & 0o170000;
        ensure!(
            matches!(kind, 0 | 0o100000 | 0o040000),
            "Special files and symlinks are not allowed in bundles"
        );
        if name == "media/" {
            ensure!(
                member.is_dir() && member.size() == 0,
                "Invalid media directory"
            );
            continue;
        }
        ensure!(
            !member.is_dir() && kind != 0o040000,
            "Expected a regular bundle member"
        );
        let limit = if name == "post.md" {
            crate::document::MAX_FILE as u64
        } else {
            crate::media::MAX_BLOB
        };
        total += member.size();
        ensure!(
            member.size() <= limit
                && total <= crate::media::MAX_MEDIA_PER_POST + crate::document::MAX_FILE as u64,
            "Expanded bundle exceeds size limit"
        );
        let dest = library::checked_path(temp.path(), Path::new(&name))?;
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let expected = member.size();
        let mut output = File::create(&dest)?;
        ensure!(
            std::io::copy(&mut (&mut member).take(limit + 1), &mut output)? == expected,
            "Bundle member size mismatch"
        );
    }
    let path = temp.path().join("post.md");
    let post = library::read_post(&path)?;
    let expected = post
        .metadata
        .attachments
        .iter()
        .map(|a| a.hash.as_str())
        .collect::<BTreeSet<_>>();
    let media = temp.path().join("media");
    if media.exists() {
        for entry in std::fs::read_dir(media)? {
            ensure!(
                expected.contains(
                    entry?
                        .file_name()
                        .to_str()
                        .context("Invalid media filename")?
                ),
                "Bundle contains undeclared media"
            );
        }
    }
    let loaded = Loaded {
        post,
        path,
        _temporary: Some(temp),
    };
    loaded.verify_media()?;
    Ok(loaded)
}

impl Loaded {
    pub fn media_path(&self, attachment: &Attachment) -> Result<PathBuf> {
        let parent = self.path.parent().context("Post has no directory")?;
        let media = library::checked_path(parent, &Path::new("media").join(&attachment.hash))?;
        if media.exists() {
            return Ok(media);
        }
        library::checked_path(
            parent,
            &Path::new(self.path.file_name().unwrap())
                .with_extension("media")
                .join(&attachment.hash),
        )
    }
    pub fn verify_media(&self) -> Result<Vec<String>> {
        let mut missing = Vec::new();
        for attachment in &self.post.metadata.attachments {
            let path = self.media_path(attachment)?;
            if path.exists() {
                verify_media(&path, attachment)?;
            } else {
                missing.push(attachment.hash.clone());
            }
        }
        Ok(missing)
    }
}

pub fn verify_media(path: &Path, attachment: &Attachment) -> Result<()> {
    stream_media(path, &mut std::io::sink(), attachment).map(drop)
}

/// Return the same file handle we verified, so replacing a path after the
/// digest check cannot substitute different bytes for a transfer.
pub(crate) fn open_verified(path: &Path, attachment: &Attachment) -> Result<File> {
    let mut file = stream_media(path, &mut std::io::sink(), attachment)?;
    file.rewind()?;
    Ok(file)
}

fn stream_media(path: &Path, output: &mut impl Write, attachment: &Attachment) -> Result<File> {
    attachment.validate()?;
    let meta = path.symlink_metadata()?;
    ensure!(
        meta.is_file() && !meta.file_type().is_symlink() && meta.len() == attachment.size,
        "Media length/type mismatch"
    );
    let mut reader = File::open(path)?.take(attachment.size + 1);
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    let mut length = 0;
    loop {
        let n = reader.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
        output.write_all(&buffer[..n])?;
        length += n as u64;
    }
    ensure!(
        length == attachment.size && hex::encode(hash.finalize()) == attachment.hash,
        "Media digest mismatch"
    );
    Ok(reader.into_inner())
}

pub(crate) fn copy_verified(
    source: &Path,
    destination: &Path,
    attachment: &Attachment,
) -> Result<()> {
    if destination.exists() {
        return verify_media(destination, attachment);
    }
    let parent = destination.parent().context("Media has no parent")?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    stream_media(source, &mut tmp, attachment)?;
    tmp.flush()?;
    tmp.as_file().sync_all()?;
    tmp.persist_noclobber(destination)?;
    library::sync_directory(parent)
}

pub(crate) fn retain_media(blobs: &BlobStore, path: &Path, attachment: &Attachment) -> Result<()> {
    verify_media(path, attachment)?;
    if blobs.available(attachment)
        && verify_media(&blobs.path(&attachment.hash)?, attachment).is_ok()
    {
        return Ok(());
    }
    let mut temporary = blobs.temporary()?;
    std::io::copy(
        &mut File::open(path)?.take(attachment.size + 1),
        &mut temporary,
    )?;
    blobs.persist(temporary, attachment)
}

impl Store {
    pub fn ingest_file(&self, path: &Path) -> Result<Document> {
        Ok(self.ingest(path)?.post)
    }

    pub fn ingest(&self, path: &Path) -> Result<ImportReport> {
        let loaded = load(path)?;
        loaded.verify_media()?;
        for attachment in &loaded.post.metadata.attachments {
            let source = loaded.media_path(attachment)?;
            if source.exists() {
                retain_media(self.blobs(), &source, attachment)?;
            }
        }
        let post = self.import_document(&loaded.post.to_markdown()?)?;
        let public = self.connection()?.query_row(
            "SELECT EXISTS(SELECT 1 FROM public_log WHERE post_id=?)",
            [&post.id],
            |row| row.get::<_, bool>(0),
        )?;
        let mut missing_media = Vec::new();
        for attachment in &post.metadata.attachments {
            if !self.media_available_for(&post.id, attachment)? {
                missing_media.push(attachment.hash.clone());
            }
        }
        Ok(ImportReport {
            post,
            availability: if public {
                "public_local"
            } else {
                "private_local"
            },
            missing_media,
            signature_verified: true,
        })
    }

    pub fn export(&self, id: &str, destination: &Path) -> Result<ExportReport> {
        let post = self.get(id)?.context("Post not found")?;
        self.export_post(&post, destination, None)
    }

    pub(crate) fn export_post(
        &self,
        post: &Document,
        destination: &Path,
        pack: Option<&str>,
    ) -> Result<ExportReport> {
        let id = &post.id;
        let mut missing_media = Vec::new();
        let mut available = Vec::new();
        for a in &post.metadata.attachments {
            if !crate::media::allowed_for(&*self.connection()?, id, a)? {
                missing_media.push(a.hash.clone());
                continue;
            }
            let adjacent = self
                .post_path(id)?
                .parent()
                .unwrap()
                .join("media")
                .join(&a.hash);
            let path = if adjacent.exists() {
                adjacent
            } else {
                self.blobs().path(&a.hash)?
            };
            if path.exists() {
                verify_media(&path, a)?;
                available.push((a, path));
            } else {
                missing_media.push(a.hash.clone());
            }
        }
        let path = if is_bundle(destination) {
            destination.to_path_buf()
        } else if destination.is_dir() || destination.extension().is_none() {
            destination.join("post.md")
        } else {
            destination.to_path_buf()
        };
        let parent = path.parent().context("Export path has no parent")?;
        std::fs::create_dir_all(parent)?;
        if is_bundle(&path) {
            let mut temp = tempfile::NamedTempFile::new_in(parent)?;
            let mut zip = zip::ZipWriter::new(temp.as_file_mut());
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored)
                .unix_permissions(0o600);
            zip.start_file("post.md", options)?;
            zip.write_all(post.to_markdown()?.as_bytes())?;
            for (a, source) in available {
                zip.start_file(format!("media/{}", a.hash), options)?;
                stream_media(&source, &mut zip, a)?;
            }
            zip.finish()?;
            temp.as_file().sync_all()?;
            temp.persist_noclobber(&path)?;
            library::sync_directory(parent)?;
        } else {
            if path.exists() {
                ensure!(
                    library::read_post(&path)?.id == post.id,
                    "Export destination already contains different content"
                );
            } else {
                let text = match pack {
                    Some(digest) => format!(
                        "+++\nproof_pack = \"{digest}\"\n{}+++\n{}",
                        post.header, post.body
                    ),
                    None => post.to_markdown()?,
                };
                library::atomic_write(&path, text.as_bytes(), false)?;
            }
            let media = library::create_directories(parent, Path::new("media"))?;
            for (a, source) in available {
                copy_verified(
                    &source,
                    &library::checked_path(&media, Path::new(&a.hash))?,
                    a,
                )?;
            }
        }
        Ok(ExportReport {
            id: post.id.clone(),
            path,
            missing_media,
        })
    }
}
