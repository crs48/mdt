use mdt_core::{Store, outbox::Destination};
fn destination(platform: &str) -> Destination {
    Destination {
        platform: platform.into(),
        account: "verified-account".into(),
        payload: "{\"text\":\"Hello\"}".into(),
    }
}

#[test]
fn post_and_destinations_commit_atomically_and_retries_reuse_both() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    let fingerprint = "a".repeat(64);
    let invalid = store.publish_once_to(
        "Hello".into(),
        None,
        vec![],
        Some(("once", &fingerprint)),
        &[destination("x"), destination("x")],
    );
    assert!(invalid.is_err());
    assert!(store.feed(None, false, None).unwrap().posts.is_empty());
    assert!(store.social_outbox().unwrap().is_empty());
    let post = store
        .publish_once_to(
            "Hello".into(),
            None,
            vec![],
            Some(("once", &fingerprint)),
            &[destination("x"), destination("bluesky")],
        )
        .unwrap();
    assert_eq!(store.social_outbox().unwrap().len(), 2);
    drop(store);
    let store = Store::open(root.path()).unwrap();
    let replay = store
        .publish_once_to(
            "Hello".into(),
            None,
            vec![],
            Some(("once", &fingerprint)),
            &[destination("x"), destination("bluesky")],
        )
        .unwrap();
    assert_eq!(post, replay);
    assert_eq!(store.social_outbox().unwrap().len(), 2);
}

#[test]
fn crash_recovery_distinguishes_before_and_during_a_provider_send() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    let post = store
        .publish_once_to(
            "Hello".into(),
            None,
            vec![],
            None,
            &[destination("x"), destination("bluesky")],
        )
        .unwrap();
    store
        .delivery_state(&post.id, "x", "preparing", None, None)
        .unwrap();
    store
        .delivery_state(&post.id, "bluesky", "sending", None, None)
        .unwrap();
    drop(store);
    let store = Store::open(root.path()).unwrap();
    let deliveries = store.social_outbox().unwrap();
    assert_eq!(
        deliveries
            .iter()
            .find(|d| d.platform == "x")
            .unwrap()
            .status,
        "failed"
    );
    assert_eq!(
        deliveries
            .iter()
            .find(|d| d.platform == "bluesky")
            .unwrap()
            .status,
        "uncertain"
    );
    store
        .delivery_state(
            &post.id,
            "bluesky",
            "sent",
            None,
            Some("https://bsky.app/profile/example/post/123"),
        )
        .unwrap();
    assert!(
        store
            .delivery_state(&post.id, "bluesky", "sending", None, None)
            .is_err()
    );
}
