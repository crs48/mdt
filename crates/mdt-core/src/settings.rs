//! Editable TOML configuration. Transaction journals and network data stay JSON.
use crate::library::{atomic_write, checked_path, read_bounded, sync_directory};
use anyhow::{Context, Result, ensure};
use serde::{Serialize, de::DeserializeOwned};
use std::{fs, path::Path};

fn limit(name: &str) -> usize {
    // Vibe keeps the full local conversation history, including archived chats.
    if name == "vibe-workspace" {
        64 * 1024 * 1024
    } else {
        1024 * 1024
    }
}

fn encoded<T: Serialize + DeserializeOwned>(name: &str, value: &T) -> Result<String> {
    let text = toml::to_string_pretty(value)?;
    ensure!(
        text.len() <= limit(name),
        "TOML settings exceed {} MiB",
        limit(name) / (1024 * 1024)
    );
    // Never replace authoritative settings with a lossy format conversion.
    let decoded: T = toml::from_str(&text)?;
    ensure!(
        serde_json::to_value(value)? == serde_json::to_value(decoded)?,
        "Settings cannot be represented losslessly as TOML"
    );
    Ok(text)
}

/// Call while holding the profile/settings writer lock. Once TOML exists it is
/// authoritative: parse errors never cause a fallback to stale JSON or defaults.
pub fn load<T: Serialize + DeserializeOwned>(
    root: &Path,
    name: &str,
    default: impl FnOnce() -> T,
) -> Result<T> {
    let path = checked_path(root, Path::new(&format!("{name}.toml")))?;
    let legacy = checked_path(root, Path::new(&format!("{name}.json")))?;
    let backup = checked_path(root, Path::new(&format!("{name}.json.migrated")))?;
    if path.try_exists()? {
        let raw = String::from_utf8(read_bounded(&path, limit(name))?)?;
        let value = toml::from_str(&raw)
            .with_context(|| format!("Invalid authoritative settings: {}", path.display()))?;
        // Finish an interrupted migration only after validating the new source.
        if legacy.try_exists()? && !backup.try_exists()? {
            fs::rename(&legacy, &backup)?;
            sync_directory(root)?;
        }
        return Ok(value);
    }
    ensure!(
        !backup.try_exists()?,
        "Authoritative TOML settings are missing: {}; restore them explicitly (legacy backup: {})",
        path.display(),
        backup.display()
    );
    let value = if legacy.try_exists()? {
        serde_json::from_slice(&read_bounded(&legacy, limit(name))?)
            .with_context(|| format!("Invalid legacy settings: {}", legacy.display()))?
    } else {
        default()
    };
    atomic_write(&path, encoded(name, &value)?.as_bytes(), false)?;
    if legacy.try_exists()? {
        fs::rename(&legacy, &backup)?;
        sync_directory(root)?;
    }
    Ok(value)
}

pub fn save<T: Serialize + DeserializeOwned>(root: &Path, name: &str, value: &T) -> Result<()> {
    let path = checked_path(root, Path::new(&format!("{name}.toml")))?;
    atomic_write(&path, encoded(name, value)?.as_bytes(), true)
}
