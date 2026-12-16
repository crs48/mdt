//! Early previews wrote to the unversioned macOS profile. A v5 reader must
//! never open those files for writing or reinterpret the old signing key.
use anyhow::Result;
use std::path::{Path, PathBuf};

pub(super) fn resolve(default: PathBuf) -> Result<PathBuf> {
    select(default, std::env::var_os("MDT_PROFILE").map(PathBuf::from))
}

fn select(default: PathBuf, explicit: Option<PathBuf>) -> Result<PathBuf> {
    // A caller specifying a profile must see errors for that exact profile.
    if let Some(path) = explicit {
        return Ok(path);
    }
    if !cfg!(target_os = "macos") || !legacy(&default)? {
        return Ok(default);
    }
    let mut sibling = default.into_os_string();
    sibling.push("-v5");
    Ok(PathBuf::from(sibling))
}

fn legacy(root: &Path) -> Result<bool> {
    let marker = mdt_core::library::checked_path(root, Path::new(".mdt/state/journal/ready.json"))?;
    if !marker.try_exists()? {
        return Ok(false);
    }
    let manifest: serde_json::Value =
        serde_json::from_slice(&mdt_core::library::read_bounded(&marker, 4096)?)?;
    // Do not mask malformed manifests or an unknown future format.
    Ok(manifest["format"] == "mdt.library.v1"
        && match manifest.get("document_format") {
            None => true,
            Some(value) => matches!(
                value.as_str(),
                Some("mdt.post.v1" | "mdt.post.v2" | "mdt.post.v3" | "mdt.post.v4")
            ),
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn versioned_profile_leaves_legacy_manifest_untouched() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path().join("com.mdt.app");
        assert_eq!(select(root.clone(), None)?, root);
        let marker = root.join(".mdt/state/journal/ready.json");
        fs::create_dir_all(marker.parent().unwrap())?;
        let old = r#"{"format":"mdt.library.v1"}"#;
        fs::write(&marker, old)?;
        assert!(legacy(&root)?);
        assert_eq!(select(root.clone(), Some(root.clone()))?, root);
        if cfg!(target_os = "macos") {
            assert_eq!(
                select(root.clone(), None)?,
                dir.path().join("com.mdt.app-v5")
            );
        }
        assert_eq!(fs::read_to_string(&marker)?, old);
        for version in ["mdt.post.v5", "mdt.post.v6"] {
            fs::write(
                &marker,
                format!(r#"{{"format":"mdt.library.v1","document_format":"{version}"}}"#),
            )?;
            assert_eq!(select(root.clone(), None)?, root);
        }
        fs::write(&marker, "bad manifest")?;
        assert!(legacy(&root).is_err());
        Ok(())
    }
}
