use mdt_core::{Document, Identity, Store, store::SyncPage};

#[test]
fn legacy_json_and_toml_have_identical_signing_bytes_and_ids() {
    let legacy = include_str!("fixtures/legacy-post.md");
    let post = Document::from_markdown(legacy).unwrap();
    assert_eq!(
        post.id,
        "24ab37f6d5ae41a3b8f665bfc31134af1987bd41376b73ebb593a3fb8fcaee2c"
    );
    let file = post.to_markdown().unwrap();
    assert!(file.starts_with("+++\n"));
    assert!(!file.contains("reply_to ="));
    assert!(!file.contains("source ="));
    assert!(file.contains("[[metadata.attachments]]"));
    let decorated = file
        .replacen("+++\n", "+++\n# Local comment, not signed\n", 1)
        .replace("[metadata]", "[metadata] # Same data, different formatting");
    let decoded = Document::from_markdown(&decorated).unwrap();
    assert_eq!(decoded, post);
    assert_eq!(
        decoded.signing_bytes().unwrap(),
        post.signing_bytes().unwrap()
    );
    let json: serde_json::Value =
        serde_json::from_slice(&post.signing_bytes().unwrap()[19..]).unwrap();
    assert!(json["metadata"]["reply_to"].is_null());
    assert!(json["metadata"]["source"].is_null());
    for invalid in [
        legacy.replace("\"metadata\":", "\"unexpected\": 1, \"metadata\":"),
        legacy.replace("\"format\":", "\"format\": \"mdt.post.v1\", \"format\":"),
        file.replace("created_at = 1795762094", "created_at = 1795762094.0"),
        file.replace(
            "created_at = 1795762094",
            "created_at = 2026-11-27T00:00:00Z",
        ),
        file.replace("created_at = 1795762094", "created_at = \"1795762094\""),
        file.replace("[metadata]", "[metadata]\nreply_to = false"),
        file.replace(
            "[[metadata.attachments]]",
            "[[metadata.attachments]]\nextra = true",
        ),
        file.replacen("+++\n", &format!("+++\n#{}\n", "x".repeat(16 * 1024)), 1),
    ] {
        assert!(Document::from_markdown(&invalid).is_err());
    }
}

#[test]
fn toml_preserves_multiline_metadata_fences_and_exact_body_bytes() {
    let key = Identity::from_seed([7; 32]);
    let body = "\r\n+++\n---\n\n世界 café e\u{301}  \r\n";
    let post = Document::create(
        &key,
        "Quoted \"name\"",
        body.into(),
        Some("a".repeat(64)),
        Some(mdt_core::Source {
            platform: "bluesky".into(),
            account: "did:plc:example\n+++\nquoted \" text".into(),
            post_id: "abc".into(),
            url: "https://example.test/post/abc".into(),
            created_at: "2026-11-27T00:00:00Z".into(),
        }),
    )
    .unwrap();
    let file = post.to_markdown().unwrap();
    assert_eq!(Document::from_markdown(&file).unwrap(), post);
    assert!(file.ends_with(body));
    assert!(Document::from_markdown(&file.replace("\r\n", "\n")).is_err());
}

#[test]
fn portable_signature_preserves_exact_markdown_and_rejects_tampering() {
    let key = Identity::from_seed([7; 32]);
    let body = "# Café\n\n$E=mc^2$\n\n```mermaid\nflowchart LR\n A-->B\n```\n";
    let post = Document::create(&key, "Alice", body.into(), None, None).unwrap();
    let file = post.to_markdown().unwrap();
    assert!(file.starts_with("+++\n"));
    assert_eq!(Document::from_markdown(&file).unwrap(), post);
    assert!(Document::from_markdown(&file.replace("Café", "Cafe")).is_err());
    assert!(Document::from_markdown(&file.replace("Alice", "Mallory")).is_err());
    assert!(Document::from_markdown(&file.replacen("+++\n", "+++\nunexpected = 1\n", 1)).is_err());
    assert!(
        Document::from_markdown(&file.replace("format =", "format = \"mdt.post.v1\"\nformat ="))
            .is_err()
    );
    let mut forged = post;
    forged.metadata.author = Identity::from_seed([8; 32]).public_key();
    assert!(forged.verify().is_err());
}

#[test]
fn ed25519_matches_rfc8032_vector_one() {
    let seed =
        hex::decode("9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60").unwrap();
    let identity = Identity::from_seed(seed.try_into().unwrap());
    assert_eq!(
        identity.public_key(),
        "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a"
    );
    assert_eq!(
        identity.sign(b""),
        "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e065224901555fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b"
    );
}

#[test]
fn local_publish_survives_restart_and_sync_is_atomic_and_idempotent() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let alice = Store::open(a.path()).unwrap();
    alice.set_setting("name", "Alice").unwrap();
    alice.set_setting("draft", "offline draft").unwrap();
    let post = alice.publish("A post saved offline".into(), None).unwrap();
    assert_eq!(alice.deliveries().unwrap().len(), 1);
    assert!(alice.setting("draft").unwrap().is_none());
    assert!(Store::open(a.path()).is_err());
    drop(alice);
    let alice = Store::open(a.path()).unwrap();
    assert_eq!(alice.get(&post.id).unwrap().unwrap(), post);
    let bob = Store::open(b.path()).unwrap();
    let page = alice.public_page(0).unwrap();
    assert_eq!(bob.ingest_page("alice", 0, &page).unwrap(), 1);
    assert_eq!(bob.ingest_page("alice", 0, &page).unwrap(), 0);
    assert_eq!(bob.feed(None, false, None).unwrap().posts.len(), 1);
    let mut invalid = post.clone();
    invalid.body = "tampered".into();
    assert!(
        bob.ingest_page(
            "other",
            0,
            &SyncPage {
                posts: vec![invalid],
                next: 1,
                more: false
            }
        )
        .is_err()
    );
    assert_eq!(bob.peer_cursor("other").unwrap(), 0);
    assert_eq!(bob.public_page(0).unwrap().posts[0], post);
}

#[test]
fn imported_files_stay_local_until_explicitly_shared() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    let post = Document::create(store.identity(), "Me", "local import".into(), None, None).unwrap();
    store.import_document(&post.to_markdown().unwrap()).unwrap();
    assert!(store.public_page(0).unwrap().posts.is_empty());
    store.make_public(&post.id).unwrap();
    assert_eq!(store.public_page(0).unwrap().posts.len(), 1);
}

#[test]
fn encoded_imports_cannot_exceed_a_peer_frame() {
    let key = Identity::from_seed([1; 32]);
    let source = mdt_core::Source {
        platform: "x".into(),
        account: "123".into(),
        post_id: "456".into(),
        url: "https://x.com/i/status/456".into(),
        created_at: "2026-01-01".into(),
    };
    assert!(
        Document::create(
            &key,
            "Importer",
            "\u{0001}".repeat(256 * 1024),
            None,
            Some(source)
        )
        .is_err()
    );
}

#[test]
fn keyset_pagination_has_no_gaps_and_follow_filter_is_explicit() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    let key = Identity::from_seed([2; 32]);
    for i in 0..101 {
        let post = Document::create(&key, "Friend", format!("Post {i}"), None, None).unwrap();
        store.import_document(&post.to_markdown().unwrap()).unwrap();
    }
    assert!(store.feed(None, true, None).unwrap().posts.is_empty());
    store.follow(&key.public_key(), "Friend", true).unwrap();
    let mut ids = std::collections::HashSet::new();
    let mut cursor = None;
    loop {
        let page = store.feed(cursor, true, None).unwrap();
        for post in page.posts {
            assert!(ids.insert(post.id));
        }
        cursor = page.next;
        if cursor.is_none() {
            break;
        }
    }
    assert_eq!(ids.len(), 101);
    store.block(&key.public_key()).unwrap();
    assert!(store.feed(None, false, None).unwrap().posts.is_empty());
}

#[test]
fn long_form_v2_preserves_markdown_and_keeps_wire_and_legacy_limits() {
    let key = Identity::from_seed([21; 32]);
    let body = format!(
        "# Title\n\nSubtitle\n\n{}",
        "Long-form Markdown.\n\n".repeat(5000)
    );
    let article = Document::create(&key, "Writer", body.clone(), None, None).unwrap();
    assert_eq!(
        Document::from_markdown(&article.to_markdown().unwrap())
            .unwrap()
            .body,
        body
    );
    let mut legacy = article.clone();
    legacy.metadata.format = "mdt.post.v1".into();
    let bytes = legacy.signing_bytes().unwrap();
    use sha2::{Digest, Sha256};
    legacy.id = hex::encode(Sha256::digest(&bytes));
    legacy.signature = key.sign(&bytes);
    assert!(legacy.verify().is_err());
    assert!(
        Document::create(
            &key,
            "Writer",
            "x".repeat(mdt_core::document::MAX_BODY + 1),
            None,
            None
        )
        .is_err()
    );
    assert!(
        Document::create(
            &key,
            "Writer",
            "\t".repeat(mdt_core::document::MAX_BODY),
            None,
            None
        )
        .is_err()
    );
}
