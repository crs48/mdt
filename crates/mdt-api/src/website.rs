//! Export to a dedicated repository. Only the first export installs the
//! template, so future updates preserve the owner's theme and host setup.
use anyhow::{Context, Result, ensure};
use mdt_core::{
    Store,
    document::valid_id,
    library::read_bounded,
    website::{Hosting, Settings},
};
use std::{collections::HashSet, fs, path::Path};

macro_rules! template {
    ($($file:literal),+ $(,)?) => {
        &[$(($file, include_str!(concat!("../../../apps/site/", $file)))),+]
    };
}

const FILES: &[(&str, &str)] = template!(
    "package.json",
    "package-lock.json",
    "build.mjs",
    "render.mjs",
    "content.mjs",
    "style.css",
    "browser.js",
    "server.mjs",
    "api/site.mjs",
    "vercel.json",
    "README.md",
);

fn check_previous(dir: &Path, author: &str) -> Result<()> {
    ensure!(
        dir.symlink_metadata()?.is_dir(),
        "Expected a site data directory"
    );
    let signed: serde_json::Value =
        serde_json::from_slice(&read_bounded(&dir.join("profile.json"), 1024 * 1024)?)?;
    ensure!(
        signed["profile"]["format"] == "mdt.site/1" && signed["profile"]["author"] == author,
        "Choose an empty directory or this author's previous website"
    );
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        ensure!(
            entry.file_type()?.is_file()
                && (matches!(name.as_ref(), "profile.json" | "posts.json") || valid_id(&name)),
            "Move custom files outside the managed site-data folder before exporting"
        );
    }
    Ok(())
}

fn check_empty(root: &Path) -> Result<()> {
    for entry in fs::read_dir(root)? {
        ensure!(
            matches!(
                entry?.file_name().to_str(),
                Some(".git" | ".mdt-export.lock" | ".DS_Store")
            ),
            "Choose an empty folder for your website or a previous MDT website export"
        );
    }
    Ok(())
}

pub fn export(store: &Store, settings: &Settings, root: &Path) -> Result<usize> {
    fs::create_dir_all(root)?;
    let root = root.canonicalize()?;
    ensure!(
        !root.starts_with(store.root().canonicalize()?),
        "Keep the public site outside your private MDT library"
    );
    let data = root.join("site-data");
    let backup = root.join(".mdt-previous");
    if !data.try_exists()? && !backup.try_exists()? {
        check_empty(&root)?;
    }
    let lock = mdt_core::library::checked_path(&root, Path::new(".mdt-export.lock"))?;
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(lock)?;
    lock.try_lock()
        .context("Another website export is running")?;
    let author = store.identity().public_key();
    if backup.try_exists()? {
        check_previous(&backup, &author)?;
        if !data.try_exists()? {
            fs::rename(&backup, &data)?;
        } else {
            check_previous(&data, &author)?;
            fs::remove_dir_all(&backup)?;
        }
    }
    let update = data.try_exists()?;
    if update {
        check_previous(&data, &author)?;
    } else {
        check_empty(&root)?;
    }
    let posts = if settings.hosting == Hosting::Pages {
        store.site_posts()?
    } else {
        vec![]
    };
    let signed = store.signed_site(settings, &posts)?;
    let staging = tempfile::Builder::new()
        .prefix(".mdt-export-")
        .tempdir_in(&root)?;
    let next = staging.path().join("site-data");
    fs::create_dir(&next)?;
    fs::write(
        next.join("profile.json"),
        serde_json::to_vec_pretty(&signed)?,
    )?;
    fs::write(next.join("posts.json"), serde_json::to_vec(&posts)?)?;
    let mut media = HashSet::new();
    let mut size = 0;
    for (post, attachment) in posts
        .iter()
        .flat_map(|p| p.metadata.attachments.iter().map(move |a| (p, a)))
    {
        if !media.insert(&attachment.hash) {
            continue;
        }
        size += attachment.size;
        ensure!(size <= 512 * 1024 * 1024, "More than 512 MiB of site media");
        ensure!(
            store.media_available_for(&post.id, attachment)?,
            "Download {} before exporting",
            attachment.name
        );
        let bytes = store
            .blobs()
            .verified_bytes(attachment)
            .with_context(|| format!("Download {} before exporting", attachment.name))?;
        fs::write(next.join(&attachment.hash), bytes)?;
    }
    if update {
        fs::rename(&data, &backup)?;
    } else {
        let mut created = Vec::new();
        let install = (|| -> Result<()> {
            for (file, text) in FILES.iter().copied().chain([
                (
                    "verified-media.ts",
                    include_str!("../../../apps/web/src/verified-media.ts"),
                ),
                (
                    "signature.ts",
                    include_str!("../../../apps/web/src/signature.ts"),
                ),
                (
                    ".github/workflows/pages.yml",
                    include_str!("../../../apps/site/pages.yml"),
                ),
                (
                    ".gitignore",
                    "/node_modules/\n/dist/\n/.mdt-*\n/.vercel/\n.env*\n",
                ),
            ]) {
                let path = root.join(file);
                fs::create_dir_all(path.parent().unwrap())?;
                fs::write(&path, text)?;
                created.push(path);
            }
            fs::rename(&next, &data)?;
            Ok(())
        })();
        if let Err(error) = install {
            for path in created {
                let _ = fs::remove_file(path);
            }
            let _ = fs::remove_dir(root.join("api"));
            let _ = fs::remove_dir(root.join(".github/workflows"));
            let _ = fs::remove_dir(root.join(".github"));
            return Err(error);
        }
        return Ok(posts.len());
    }
    if let Err(error) = fs::rename(&next, &data) {
        fs::rename(&backup, &data)?;
        return Err(error.into());
    }
    fs::remove_dir_all(backup)?;
    Ok(posts.len())
}
