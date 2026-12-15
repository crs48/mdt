use mdt_core::Store;

#[test]
fn counts_stored_post_data_and_deduplicated_blobs_even_when_private() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    let usage = store.storage_usage().unwrap();
    assert_eq!(
        (usage.posts, usage.post_bytes, usage.media_bytes),
        (0, 0, 0)
    );

    let blob = store.blobs().import_bytes("draft.txt", b"mine").unwrap();
    store.blobs().import_bytes("other.txt", b"mine").unwrap();
    assert_eq!(store.storage_usage().unwrap().media_bytes, 4);
    assert!(store.public_attachment(&blob.hash).unwrap().is_none());

    let public = store.publish("hi".into(), None).unwrap();
    let usage = store.storage_usage().unwrap();
    assert_eq!(usage.posts, 1);
    // The quota reserves a full proof even if the current one is compact.
    let reserved = serde_json::to_vec(&public).unwrap().len() - public.signature.len()
        + mdt_core::proof::MAX_PROOF_TEXT;
    assert_eq!(usage.post_bytes, reserved as i64);
    assert!(usage.post_byte_limit > usage.post_bytes);
    assert!(usage.media_byte_limit > usage.media_bytes);
    assert!(usage.post_limit > usage.posts);
}

#[test]
fn plugged_power_policy_is_persistent() {
    let dir = tempfile::tempdir().unwrap();
    let config = r#"{"mode":"plugged","network":"unknown"}"#;
    let store = Store::open(dir.path()).unwrap();
    store.set_setting("seeding_config", config).unwrap();
    drop(store);
    let reopened = Store::open(dir.path()).unwrap();
    assert_eq!(
        reopened.setting("seeding_config").unwrap().as_deref(),
        Some(config)
    );
}

#[test]
fn sharing_separates_identically_named_private_and_public_attachments() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    let private = store.blobs().import_bytes("note.txt", b"draft").unwrap();
    let shared = store.blobs().import_bytes("note.txt", b"final").unwrap();
    let post = store
        .publish_with_attachments("read".into(), None, vec![shared.clone()])
        .unwrap();
    let page = store.public_page(0).unwrap();
    assert_eq!(page.posts[0].metadata.attachments, vec![shared.clone()]);
    assert!(store.media_available_for(&post.id, &shared).unwrap());
    assert!(!store.media_available_for(&post.id, &private).unwrap());
    assert!(store.public_attachment(&private.hash).unwrap().is_none());
    store.withdraw(&post.id, String::new()).unwrap();
    assert!(
        store
            .public_page(0)
            .unwrap()
            .posts
            .iter()
            .all(|p| p.id != post.id)
    );
    assert!(store.public_attachment(&shared.hash).unwrap().is_none());
    assert!(store.blobs().available(&shared));
}
