use mdt_social::{aliases, auth::Account};
use serde_json::json;

#[test]
fn x_alias_vectors_are_case_insensitive_namespaced_and_portable() {
    let hash = "cb97956934ca35752f7c5413853e88d53333ba0131d7261804438edea316c754";
    for username in ["Alice", "@ALICE", " alice "] {
        assert_eq!(aliases::x_hash(username).unwrap(), hash);
    }
    assert_ne!(aliases::x_hash("alice_").unwrap(), hash);
    for invalid in [
        "",
        "@@alice",
        "alice.bsky.social",
        "a b",
        "álîce",
        "a".repeat(16).as_str(),
    ] {
        assert!(aliases::x_hash(invalid).is_err());
    }
    let reference = aliases::reference("Alice", Some("123")).unwrap();
    let parsed = aliases::parse(&reference).unwrap();
    assert_eq!(parsed.hash, hash);
    assert_eq!(parsed.account.as_deref(), Some("123"));
    assert!(aliases::parse(&format!("{reference}&account=999")).is_err());
}

#[test]
fn imports_keep_numeric_x_ids_and_do_not_guess_bluesky_identities() {
    let entities = json!({"user_mentions":[{"screen_name":"Alice","id_str":"123"}]});
    let text = aliases::imported_text(
        "🦋 @ALICE. @bob and alice@example.com @alice.bsky.social",
        &entities,
    );
    assert!(text.contains(&format!(
        "[@ALICE]({})",
        aliases::reference("alice", Some("123")).unwrap()
    )));
    assert!(text.contains(&aliases::reference("bob", None).unwrap()));
    assert!(!text.contains("https://bsky.app"));
    assert_eq!(text.matches("mdt://alias/x/").count(), 2);
}

#[test]
fn local_alias_resolution_rejects_reassignment_expiry_and_unlinked_accounts() {
    let account = Account {
        platform: "x".into(),
        id: "123".into(),
        handle: "Alice".into(),
        name: "Alice".into(),
        verified_at: 1000,
        legacy_alias: Some(aliases::x_hash("Alice").unwrap()),
    };
    let bsky = Account {
        platform: "bluesky".into(),
        id: "did:plc:abcdefghijklmnopqrstuvwx".into(),
        handle: "alice.bsky.social".into(),
        name: "Alice".into(),
        verified_at: 1000,
        legacy_alias: None,
    };
    let reference = |id| aliases::parse(&aliases::reference("ALICE", id).unwrap()).unwrap();
    let linked = aliases::resolve(
        reference(Some("123")),
        Some(&account),
        "mdt-author",
        Some(&bsky),
        2000,
    );
    assert_eq!(linked.status, "local_oauth");
    assert_eq!(linked.bluesky_did.as_deref(), Some(bsky.id.as_str()));
    assert_eq!(linked.author.as_deref(), Some("mdt-author"));
    let reassigned = aliases::resolve(
        reference(Some("999")),
        Some(&account),
        "mdt-author",
        Some(&bsky),
        2000,
    );
    assert_eq!(reassigned.status, "account_mismatch");
    assert!(reassigned.author.is_none());
    let expired = aliases::resolve(
        reference(Some("123")),
        Some(&account),
        "mdt-author",
        Some(&bsky),
        1001 + aliases::LOCAL_CLAIM_LIFETIME,
    );
    assert_eq!(expired.status, "stale");
    assert!(expired.author.is_none());
    assert_eq!(
        aliases::resolve(reference(None), Some(&account), "key", None, 2000).status,
        "local_oauth_handle_only"
    );
    assert_eq!(
        aliases::resolve(reference(Some("123")), None, "key", None, 2000).status,
        "unresolved"
    );
}
