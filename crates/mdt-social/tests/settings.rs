use mdt_core::Store;
use mdt_social::{
    Social,
    auth::Account,
    service::{Progress, Settings},
};
use std::{collections::BTreeMap, fs, sync::Arc};

#[test]
fn provider_settings_migrate_accounts_and_resumable_jobs_to_toml() {
    let root = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(root.path()).unwrap());
    let settings = Settings {
        substack: None,
        x_client_id: "public-client-id".into(),
        accounts: BTreeMap::from([(
            "bluesky".into(),
            Account {
                platform: "bluesky".into(),
                id: "did:plc:example".into(),
                handle: "example.test".into(),
                name: "Example 🌎".into(),
                verified_at: 1795762094,
                legacy_alias: None,
            },
        )]),
        jobs: BTreeMap::from([(
            "bluesky:did:plc:example".into(),
            Progress {
                platform: "bluesky".into(),
                account: "did:plc:example".into(),
                status: "paused".into(),
                imported: 123,
                cursor: Some("opaque\ncursor\"".into()),
                ..Default::default()
            },
        )]),
    };
    fs::write(
        root.path().join("social.json"),
        serde_json::to_vec(&settings).unwrap(),
    )
    .unwrap();
    let social = Social::open(store.clone(), Arc::new(|_| {})).unwrap();
    assert_eq!(
        serde_json::to_value(social.snapshot().unwrap().settings).unwrap(),
        serde_json::to_value(&settings).unwrap()
    );
    let raw = fs::read_to_string(root.path().join("social.toml")).unwrap();
    assert!(raw.contains("[accounts.bluesky]"));
    assert!(root.path().join("social.json.migrated").is_file());
    social.configure_x("updated-client-id".into()).unwrap();
    drop(social);
    // Edit the authoritative TOML with the application closed.
    let raw = fs::read_to_string(root.path().join("social.toml"))
        .unwrap()
        .replace("updated-client-id", "edited-client-id");
    fs::write(
        root.path().join("social.toml"),
        format!("# Local settings\n{raw}"),
    )
    .unwrap();
    let social = Social::open(store, Arc::new(|_| {})).unwrap();
    let snapshot = social.snapshot().unwrap();
    assert_eq!(snapshot.settings.x_client_id, "edited-client-id");
    assert_eq!(
        snapshot.settings.jobs.values().next().unwrap().cursor,
        settings.jobs.values().next().unwrap().cursor
    );
}
