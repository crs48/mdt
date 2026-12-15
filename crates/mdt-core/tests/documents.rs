use mdt_core::{Document, Identity, Store, store::SyncPage};

#[test]
fn file_id_hashes_canonical_markdown_and_header_edits_require_a_new_signature() {
    use sha2::{Digest, Sha256};
    let key = Identity::from_seed([7; 32]);
    let post = Document::create(&key, "Alice", "Exact body\r\n".into(), None, None).unwrap();
    let file = post.to_markdown().unwrap();
    let proof_line = format!("signature = \"{}\"\n", post.signature);
    let canonical = file.replacen(&proof_line, "", 1);
    assert_eq!(canonical, post.canonical_markdown().unwrap());
    assert_eq!(post.id, hex::encode(Sha256::digest(canonical)));
    assert!(!file.contains(&format!("id = \"{}\"", post.id)));
    assert_eq!(Document::from_markdown(&file).unwrap(), post);
    for changed in [
        file.replace("[metadata]", "# unsigned comment\n[metadata]"),
        file.replace("[metadata]", "[metadata] # reformatted"),
        file.replace("name =", "name  ="),
        file.replace("\r\n", "\n"),
        format!("{file} "),
        file.replace("mdt.post.v5", "mdt.post.v4"),
        file.replace("mdt.post.v5", "mdt.post.v99"),
        file.replace("created_at = ", "created_at = 0.0 #"),
    ] {
        assert!(Document::from_markdown(&changed).is_err());
        let canonical = changed.replacen(&proof_line, "", 1);
        assert_ne!(hex::encode(Sha256::digest(canonical)), post.id);
    }
    // Updating the hash after an edit cannot repair the author's signature.
    let mut changed = post.clone();
    changed.header = changed
        .header
        .replace("[metadata]", "# comment\n[metadata]");
    changed.id = hex::encode(Sha256::digest(changed.canonical_markdown().unwrap()));
    assert!(changed.verify().is_err());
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
fn control_signatures_cannot_substitute_for_document_proofs() {
    let identity = Identity::from_seed([8; 32]);
    let mut doc = Document::create(&identity, "Alice", "Post".into(), None, None).unwrap();
    doc.signature = identity.sign(doc.id.as_bytes());
    Identity::verify(&doc.metadata.author, doc.id.as_bytes(), &doc.signature).unwrap();
    assert!(doc.verify().is_err());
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
fn long_form_preserves_markdown_and_keeps_file_and_wire_limits() {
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
    let mut future = article.clone();
    future.metadata.format = "mdt.post.v99".into();
    assert!(future.verify().is_err());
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

#[test]
fn circle_and_ai_metadata_survive_hybrid_export() -> anyhow::Result<()> {
    for file in [
        include_str!("fixtures/sealed-circle-post.mdt"),
        include_str!("fixtures/sealed-ai-circle.mdt"),
    ] {
        let post = Document::from_markdown(file)?;
        assert_eq!(post.metadata.format, "mdt.post.v5");
        assert_eq!(post.to_markdown()?, file);
    }
    Ok(())
}

#[test]
fn independently_signed_file_preserves_bytes_across_json_exchange() {
    use sha2::{Digest, Sha256};
    let file = include_str!("fixtures/sealed-post.mdt");
    let post = Document::from_markdown(file).unwrap();
    assert_eq!(
        post.id,
        hex::encode(Sha256::digest(post.canonical_markdown().unwrap()))
    );
    let wire = serde_json::to_vec(&post).unwrap();
    let received: Document = serde_json::from_slice(&wire).unwrap();
    assert_eq!(received.to_markdown().unwrap().as_bytes(), file.as_bytes());
    let mut mismatched = received;
    mismatched.metadata.name = "Someone else".into();
    assert!(mismatched.verify().is_err());
}
