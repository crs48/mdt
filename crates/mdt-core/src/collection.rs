//! Flat or nested collections contain the same signed records. Placement is a view.
use crate::{Store, library};
use anyhow::{Context, Result, ensure};
use rusqlite::params;
use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Default, Serialize)]
pub struct ImportReport {
    pub imported: usize,
    pub duplicates: usize,
    pub missing_media: usize,
    pub diagnostics: library::Report,
}
#[derive(Serialize)]
pub struct ExportReport {
    pub path: PathBuf,
    pub documents: usize,
    pub flat: bool,
    pub missing_media: usize,
}

fn documents(root: &Path, report: &mut library::Report) -> Result<Vec<PathBuf>> {
    ensure!(
        root.symlink_metadata()?.is_dir(),
        "Choose a regular collection directory"
    );
    let mut files = Vec::new();
    let mut stack = vec![root.to_owned()];
    let mut visited = 0;
    while let Some(path) = stack.pop() {
        visited += 1;
        ensure!(
            visited <= library::MAX_SCAN_FILES,
            "Collection scan exceeds entry limit"
        );
        let meta = path.symlink_metadata()?;
        if meta.file_type().is_symlink() {
            report.issue(&path, "Symbolic link ignored");
        } else if meta.is_dir() {
            for entry in fs::read_dir(path)? {
                ensure!(
                    visited + stack.len() < library::MAX_SCAN_FILES,
                    "Collection scan exceeds entry limit"
                );
                stack.push(entry?.path());
            }
        } else if meta.is_file() && library::is_document_candidate(&path, meta.len())? {
            ensure!(
                files.len() < 100_000,
                "Collection exceeds 100000 document candidates"
            );
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

impl Store {
    /// Inputs may arrive in any order and have arbitrary filenames. Never publishes.
    pub fn import_collection(&self, source: &Path) -> Result<ImportReport> {
        let mut report = ImportReport::default();
        let files = documents(source, &mut report.diagnostics)?;
        for file in files {
            let result = (|| -> Result<()> {
                let loaded = crate::portable::load(&file)?;
                let exists = self.get(&loaded.post.id)?.is_some();
                let imported = self.ingest(&file)?;
                report.missing_media += imported.missing_media.len();
                if exists {
                    report.duplicates += 1;
                } else {
                    report.imported += 1;
                }
                Ok(())
            })();
            if let Err(error) = result {
                report.diagnostics.issue(&file, error);
            }
        }
        Ok(report)
    }

    /// Export all retained versions, not just the current feed tips. A fresh
    /// directory is installed atomically; incomplete exports stay in staging.
    pub fn export_collection(
        &self,
        destination: &Path,
        flat: bool,
        include_private: bool,
    ) -> Result<ExportReport> {
        ensure!(
            !destination.try_exists()?,
            "Collection export destination already exists"
        );
        let parent = destination.parent().context("Destination has no parent")?;
        fs::create_dir_all(parent)?;
        let stage = tempfile::tempdir_in(parent)?;
        let rows = self.connection()?.prepare("SELECT p.id,m.cert FROM posts p JOIN proof_members m ON p.id=m.post_id
            WHERE (?1 OR NOT EXISTS(SELECT 1 FROM withdrawn_posts w WHERE w.post_id=p.id))
            AND (?1 OR EXISTS(SELECT 1 FROM public_log l WHERE l.post_id=p.id))
            AND NOT EXISTS(SELECT 1 FROM blocked b WHERE b.author=p.author) ORDER BY m.cert,m.position")?
            .query_map([include_private],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
        let mut missing_media = 0;
        for members in rows.chunk_by(|a, b| a.1 == b.1) {
            ensure!(members.len() <= 128, "Invalid collection group");
            let posts = members
                .iter()
                .map(|(id, _)| self.get(id)?.context("Post not found during export"))
                .collect::<Result<Vec<_>>>()?;
            let pack = (posts.len() > 1)
                .then(|| crate::archive::export_pack(stage.path(), &posts))
                .transpose()?;
            for post in posts {
                let relative = if flat {
                    PathBuf::from(format!("{}.mdt", post.id))
                } else {
                    library::relative_path(&post, false)
                        .strip_prefix("library")?
                        .to_owned()
                };
                missing_media += self
                    .export_post(&post, &stage.path().join(relative), pack.as_deref())?
                    .missing_media
                    .len();
            }
        }
        // Exports never use hard links; independently editable copies cannot alter the library.
        fs::rename(stage.path(), destination)?;
        library::sync_directory(parent)?;
        Ok(ExportReport {
            path: destination.into(),
            documents: rows.len(),
            flat,
            missing_media,
        })
    }

    /// Materialize canonical locations from signed metadata without deleting the
    /// input collection. Old files remain recoverable; the index chooses canonical copies.
    pub fn organize_library(&self) -> Result<library::Report> {
        let mut report = self.rebuild_index()?;
        let mut db = self.connection()?;
        let raw = db.prepare("SELECT id,data,path FROM posts JOIN post_files ON posts.id=post_files.post_id ORDER BY id")?
            .query_map([],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
        let tx = db.transaction()?;
        for (id, raw, source) in raw {
            let cached = serde_json::from_str(&raw)?;
            let post = library::indexed_document(self.root(), &tx, &cached, &id)?;
            let relative = library::relative_path(&post, false);
            let target = library::checked_path(self.root(), &relative)?;
            let result = (|| -> Result<()> {
                library::create_directories(self.root(), relative.parent().unwrap())?;
                if target.exists() {
                    ensure!(
                        library::read_post(&target)? == post,
                        "Canonical file has changed"
                    );
                } else {
                    let source = library::checked_path(self.root(), Path::new(&source))?;
                    library::atomic_write(
                        &target,
                        &library::read_bounded(&source, crate::document::MAX_FILE)?,
                        false,
                    )?;
                }
                library::materialize_media(self.root(), &tx, &post, &target)?;
                tx.execute(
                    "UPDATE post_files SET path=? WHERE post_id=?",
                    params![relative.to_string_lossy(), id],
                )?;
                Ok(())
            })();
            if let Err(error) = result {
                report.issue(&target, error);
            }
        }
        tx.commit()?;
        Ok(report)
    }
}
