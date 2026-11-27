use mdt_core::settings;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs};

#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    name: String,
    cursor: Option<String>,
    labels: BTreeMap<String, String>,
}

#[test]
fn migration_is_lossless_retains_backup_and_never_resurrects_stale_json() {
    let root = tempfile::tempdir().unwrap();
    let original = Settings {
        name: "Café 🌎\n+++\n\"quoted\"".into(),
        cursor: None,
        labels: BTreeMap::from([("bluesky:did:plc:abc".into(), "朋友".into())]),
    };
    let json = serde_json::to_vec(&original).unwrap();
    fs::write(root.path().join("config.json"), &json).unwrap();
    let mut current: Settings = settings::load(root.path(), "config", Settings::default).unwrap();
    assert_eq!(current, original);
    assert_eq!(
        fs::read(root.path().join("config.json.migrated")).unwrap(),
        json
    );
    assert!(!root.path().join("config.json").exists());
    current.cursor = Some("next-page".into());
    settings::save(root.path(), "config", &current).unwrap();
    let again: Settings = settings::load(root.path(), "config", Settings::default).unwrap();
    assert_eq!(again, current);
    let path = root.path().join("config.toml");
    fs::write(&path, "broken = [").unwrap();
    assert!(settings::load(root.path(), "config", Settings::default).is_err());
    fs::remove_file(path).unwrap();
    assert!(settings::load(root.path(), "config", Settings::default).is_err());
    assert_eq!(
        fs::read(root.path().join("config.json.migrated")).unwrap(),
        json
    );
}

#[test]
fn failed_conversion_and_oversized_writes_leave_authoritative_files_intact() {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("config.json"), "invalid").unwrap();
    assert!(settings::load(root.path(), "config", Settings::default).is_err());
    assert!(!root.path().join("config.toml").exists());
    assert_eq!(
        fs::read_to_string(root.path().join("config.json")).unwrap(),
        "invalid"
    );
    fs::remove_file(root.path().join("config.json")).unwrap();
    settings::load(root.path(), "config", Settings::default).unwrap();
    let before = fs::read(root.path().join("config.toml")).unwrap();
    let oversized = Settings {
        name: "x".repeat(1024 * 1024),
        ..Default::default()
    };
    assert!(settings::save(root.path(), "config", &oversized).is_err());
    assert_eq!(fs::read(root.path().join("config.toml")).unwrap(), before);
    // A crash after flushing TOML but before archiving JSON resumes safely.
    fs::write(root.path().join("config.json"), "stale or malformed JSON").unwrap();
    settings::load(root.path(), "config", Settings::default).unwrap();
    assert!(!root.path().join("config.json").exists());
    assert!(root.path().join("config.json.migrated").is_file());
}

#[cfg(unix)]
#[test]
fn settings_reject_symlinks_and_keep_private_permissions() {
    use std::os::unix::{fs::PermissionsExt, fs::symlink};
    let root = tempfile::tempdir().unwrap();
    settings::load(root.path(), "config", Settings::default).unwrap();
    assert_eq!(
        fs::metadata(root.path().join("config.toml"))
            .unwrap()
            .permissions()
            .mode()
            & 0o077,
        0
    );
    symlink("config.toml", root.path().join("linked.toml")).unwrap();
    assert!(settings::load(root.path(), "linked", Settings::default).is_err());
    assert!(settings::save(root.path(), "linked", &Settings::default()).is_err());
}
