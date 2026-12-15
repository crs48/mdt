use mdt_core::{
    Document, Identity, Source, Store,
    catalog::{Catalog, Query},
    outbox::Destination,
};
use std::{fs, path::Path};

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let dest = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &dest);
        } else {
            fs::copy(entry.path(), dest).unwrap();
        }
    }
}

#[test]
fn rebuilding_preserves_exact_signed_files() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    let sealed = include_str!("fixtures/sealed-post.mdt").to_owned();
    let post = Document::from_markdown(&sealed).unwrap();
    store.import_document(&sealed).unwrap();
    let path = store.post_path(&post.id).unwrap();
    fs::write(&path, &sealed).unwrap();
    drop(store);
    fs::remove_file(root.path().join("mdt.sqlite")).unwrap();
    let store = Store::open(root.path()).unwrap();
    store.rebuild_index().unwrap();
    assert_eq!(store.get(&post.id).unwrap().unwrap(), post);
    assert_eq!(fs::read_to_string(path).unwrap(), sealed);
    let export = root.path().join("export/post.md");
    store.export(&post.id, &export).unwrap();
    let text = fs::read_to_string(export).unwrap();
    assert_eq!(text, sealed);
    assert_eq!(Document::from_markdown(&text).unwrap(), post);
}

#[test]
fn files_and_private_state_recreate_a_profile_without_its_database_or_keys() {
    let original = tempfile::tempdir().unwrap();
    let store = Store::open(original.path()).unwrap();
    store.set_setting("name", "Portable ✨").unwrap();
    let media = original.path().join("photo.png");
    fs::write(&media, b"test attachment bytes").unwrap();
    let attachment = store.blobs().import(&media).unwrap();
    let fingerprint = "a".repeat(64);
    let post = store
        .publish_once_to(
            "Exact body \n\n世界\n".into(),
            None,
            vec![attachment.clone()],
            Some(("retry-me", &fingerprint)),
            &[Destination {
                platform: "x".into(),
                account: "123".into(),
                payload: "{}".into(),
            }],
        )
        .unwrap();
    store
        .delivery_state(&post.id, "x", "sending", None, None)
        .unwrap();
    let private = store
        .import_source(
            "Private archive".into(),
            Source {
                platform: "x".into(),
                account: "123".into(),
                post_id: "456".into(),
                url: "https://x.com/i/status/456".into(),
                created_at: "2020-01-01T00:00:00Z".into(),
            },
        )
        .unwrap()
        .unwrap();
    let friend = Identity::generate().public_key();
    store.follow(&friend, "Friend", true).unwrap();
    let blocked = Identity::generate().public_key();
    store.block(&blocked).unwrap();
    let post_path = store.post_path(&post.id).unwrap();
    assert_eq!(mdt_core::library::read_post(&post_path).unwrap(), post);
    assert!(
        post_path
            .parent()
            .unwrap()
            .join("media")
            .join(&attachment.hash)
            .exists()
    );
    let fresh = tempfile::tempdir().unwrap();
    copy_tree(
        &original.path().join("library"),
        &fresh.path().join("library"),
    );
    copy_tree(&original.path().join(".mdt"), &fresh.path().join(".mdt"));
    let recovered = Store::open(fresh.path()).unwrap();
    let report = recovered.rebuild_index().unwrap();
    assert_eq!(
        (report.indexed, report.public, report.missing_media),
        (2, 1, 0)
    );
    assert!(report.invalid.is_empty(), "{:?}", report.invalid);
    assert_eq!(recovered.get(&post.id).unwrap().unwrap(), post);
    assert_eq!(recovered.get(&private.id).unwrap().unwrap(), private);
    assert_eq!(
        recovered
            .published_request("retry-me", &fingerprint)
            .unwrap()
            .unwrap(),
        post
    );
    assert_eq!(recovered.follows().unwrap()[0].author, friend);
    assert!(recovered.is_blocked(&blocked).unwrap());
    assert_eq!(recovered.name().unwrap(), "Portable ✨");
    assert_eq!(recovered.social_outbox().unwrap()[0].status, "uncertain");
    assert!(recovered.has_source("x", "123", "456").unwrap());
    assert_eq!(
        Catalog::open(fresh.path())
            .unwrap()
            .search(Query::default(), false)
            .unwrap()
            .posts
            .len(),
        1
    );
    assert_ne!(recovered.identity().public_key(), post.metadata.author);
}

#[test]
fn tampering_removes_a_post_from_index_but_preserves_its_idempotency_and_receipts() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    let fingerprint = "a".repeat(64);
    let post = store
        .publish_once_to(
            "Original".into(),
            None,
            vec![],
            Some(("once", &fingerprint)),
            &[Destination {
                platform: "bluesky".into(),
                account: "did:plc:test".into(),
                payload: "{}".into(),
            }],
        )
        .unwrap();
    store
        .delivery_state(
            &post.id,
            "bluesky",
            "sent",
            None,
            Some("https://bsky.app/posted"),
        )
        .unwrap();
    let path = store.post_path(&post.id).unwrap();
    fs::write(
        &path,
        post.to_markdown().unwrap().replace("Original", "Tampered"),
    )
    .unwrap();
    let report = store.rebuild_index().unwrap();
    assert_eq!(report.indexed, 0);
    assert!(!report.invalid.is_empty());
    assert!(store.published_request("once", &fingerprint).is_err());
    assert_eq!(store.social_outbox().unwrap()[0].status, "sent");
    assert!(store.public_page(0).unwrap().posts.is_empty());
    fs::write(path, post.to_markdown().unwrap()).unwrap();
    assert_eq!(store.rebuild_index().unwrap().public, 1);
    assert_eq!(
        store
            .published_request("once", &fingerprint)
            .unwrap()
            .unwrap(),
        post
    );
}

#[test]
fn manually_added_signed_files_are_indexed_locally_without_publication() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    let post = Document::create(
        &Identity::generate(),
        "Someone",
        "Copied file".into(),
        None,
        None,
    )
    .unwrap();
    let path = root
        .path()
        .join(mdt_core::library::relative_path(&post, true));
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, post.to_markdown().unwrap()).unwrap();
    let report = store.rebuild_index().unwrap();
    assert_eq!((report.indexed, report.public), (1, 0));
    assert!(store.social_outbox().unwrap().is_empty());
}

#[test]
fn journal_damage_is_detected_instead_of_silently_restoring_partial_state() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    store.publish("Keep me".into(), None).unwrap();
    drop(store);
    let head: serde_json::Value = serde_json::from_slice(
        &fs::read(root.path().join(".mdt/state/journal/head.json")).unwrap(),
    )
    .unwrap();
    let seq = head["sequence"].as_u64().unwrap();
    let path = root.path().join(format!(
        ".mdt/state/journal/{:06}/{seq:020}.json",
        seq / 1000
    ));
    fs::write(path, b"{}").unwrap();
    assert!(Store::open(root.path()).is_err());
}

#[test]
fn cached_projection_cannot_recreate_missing_hybrid_signatures() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    store
        .publish("No proof in the projection".into(), None)
        .unwrap();
    drop(store);
    fs::remove_dir_all(root.path().join("library")).unwrap();
    fs::remove_dir_all(root.path().join(".mdt")).unwrap();
    assert!(Store::open(root.path()).is_err());
}

#[test]
fn corrupt_index_is_quarantined_and_rebuilt_from_retained_files() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    let post = store
        .publish("Recover after index damage".into(), None)
        .unwrap();
    drop(store);
    fs::write(root.path().join("mdt.sqlite"), b"not a SQLite database").unwrap();
    let recovered = Store::open(root.path()).unwrap();
    assert_eq!(recovered.get(&post.id).unwrap().unwrap(), post);
    assert_eq!(recovered.public_page(0).unwrap().posts.len(), 1);
    assert_eq!(
        fs::read_dir(root.path().join(".mdt/quarantine"))
            .unwrap()
            .count(),
        1
    );
}

#[test]
fn signed_files_override_stale_cache_and_missing_files_are_not_served() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    let post = store
        .publish("Authoritative Markdown".into(), None)
        .unwrap();
    let path = store.post_path(&post.id).unwrap();
    let cache = rusqlite::Connection::open(root.path().join("mdt.sqlite")).unwrap();
    let mut stale = post.clone();
    stale.body = "Database-only content".into();
    cache
        .execute(
            "UPDATE posts SET data=? WHERE id=?",
            rusqlite::params![serde_json::to_string(&stale).unwrap(), post.id],
        )
        .unwrap();
    assert_eq!(store.get(&post.id).unwrap().unwrap(), post);
    let catalog = Catalog::open(root.path()).unwrap();
    assert_eq!(catalog.document(&post.id, false).unwrap().unwrap(), post);
    assert_eq!(store.public_page(0).unwrap().posts[0], post);
    let private = Document::create(
        &Identity::generate(),
        "Private",
        "Unrelated private body".into(),
        None,
        None,
    )
    .unwrap();
    store
        .import_document(&private.to_markdown().unwrap())
        .unwrap();
    cache
        .execute(
            "UPDATE posts SET data=? WHERE id=?",
            rusqlite::params![serde_json::to_string(&private).unwrap(), post.id],
        )
        .unwrap();
    assert!(store.get(&post.id).is_err());
    assert!(catalog.document(&post.id, false).is_err());
    assert!(store.public_page(0).is_err());
    cache
        .execute(
            "UPDATE posts SET data=? WHERE id=?",
            rusqlite::params![serde_json::to_string(&stale).unwrap(), post.id],
        )
        .unwrap();
    fs::remove_file(&path).unwrap();
    assert!(store.get(&post.id).is_err());
    assert!(catalog.document(&post.id, false).is_err());
    assert!(store.public_page(0).is_err());
    store.rebuild_index().unwrap();
    assert!(store.get(&post.id).unwrap().is_none());
}

#[test]
fn refreshed_file_locator_follows_moved_signed_files() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    let asset = root.path().join("asset.txt");
    fs::write(&asset, "Late media at the moved location").unwrap();
    let attachment = store.blobs().import(&asset).unwrap();
    let post = store
        .publish_with_attachments("Moved on disk".into(), None, vec![attachment.clone()])
        .unwrap();
    let original = store.post_path(&post.id).unwrap();
    let moved = root.path().join("library/accounts/collected/post.mdt");
    fs::create_dir_all(moved.parent().unwrap()).unwrap();
    fs::rename(original, &moved).unwrap();
    store.rebuild_index().unwrap();
    assert_eq!(store.get(&post.id).unwrap().unwrap(), post);
    assert_eq!(store.post_path(&post.id).unwrap(), moved);
    let adjacent = moved.parent().unwrap().join("media").join(&attachment.hash);
    if adjacent.exists() {
        fs::remove_file(&adjacent).unwrap();
    }
    fs::remove_file(store.blobs().path(&attachment.hash).unwrap()).unwrap();
    store.blobs().import(&asset).unwrap();
    assert!(adjacent.exists());
    assert_eq!(
        store
            .public_author_page(&post.metadata.author, 0)
            .unwrap()
            .posts[0],
        post
    );
}

#[test]
fn missing_file_manifest_cannot_promote_cached_state_to_authority() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    store.publish("A committed file".into(), None).unwrap();
    drop(store);
    fs::remove_file(root.path().join(".mdt/state/journal/ready.json")).unwrap();
    let error = Store::open(root.path())
        .err()
        .expect("Missing source manifest must fail");
    assert!(error.to_string().contains("manifest is missing"));
}

#[test]
fn incompatible_profiles_stop_before_replaying_the_journal() -> anyhow::Result<()> {
    let root = tempfile::tempdir()?;
    let store = Store::open(root.path())?;
    let post = store.publish("Keep the old library intact".into(), None)?;
    drop(store);
    let manifest = root.path().join(".mdt/state/journal/ready.json");
    let current = fs::read(&manifest)?;
    let old = br#"{"format":"mdt.library.v1"}"#;
    fs::write(&manifest, old)?;
    assert!(Catalog::open(root.path()).is_err());
    let cache = root.path().join("mdt.sqlite");
    fs::remove_file(&cache)?;
    let error = Store::open(root.path()).err().expect("old profile");
    assert!(error.to_string().contains("fresh profile"));
    assert!(!cache.exists());
    assert_eq!(fs::read(&manifest)?, old);
    fs::write(manifest, current)?;
    assert_eq!(Store::open(root.path())?.get(&post.id)?, Some(post));
    Ok(())
}
