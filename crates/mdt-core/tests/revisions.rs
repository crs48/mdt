use mdt_core::{
    Document, Identity, Store,
    catalog::{Catalog, Query},
    library,
};
use sha2::{Digest, Sha256};
use std::fs;

fn resign(post: &mut Document, key: &Identity) {
    post.header = toml::to_string_pretty(&std::collections::BTreeMap::from([(
        "metadata",
        &post.metadata,
    )]))
    .unwrap();
    let bytes = post.signing_bytes().unwrap();
    post.signature = key.sign(&bytes);
    let file = format!(
        "+++\nsignature = \"{}\"\n{}+++\n{}",
        post.signature, post.header, post.body
    );
    post.id = hex::encode(Sha256::digest(file));
    post.verify().unwrap();
}

#[test]
fn revisions_are_signed_immutable_idempotent_and_merge_concurrent_heads() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    let original = store.publish("Original".into(), None).unwrap();
    let before = fs::read(store.post_path(&original.id).unwrap()).unwrap();
    let left = store
        .revise(
            vec![original.id.clone()],
            "Left".into(),
            vec![],
            Some(("edit", &"a".repeat(64))),
        )
        .unwrap();
    assert_eq!(
        store
            .revise(
                vec![original.id.clone()],
                "Left".into(),
                vec![],
                Some(("edit", &"a".repeat(64)))
            )
            .unwrap(),
        left
    );
    assert!(
        store
            .revise(
                vec![original.id.clone()],
                "Changed".into(),
                vec![],
                Some(("edit", &"b".repeat(64)))
            )
            .is_err()
    );
    let right = store
        .revise(vec![original.id.clone()], "Right".into(), vec![], None)
        .unwrap();
    assert_eq!(
        store
            .revision_history(&original.id, None)
            .unwrap()
            .heads
            .len(),
        2
    );
    assert_eq!(store.feed(None, false, None).unwrap().posts.len(), 2);
    let merge = store
        .revise(
            vec![left.id.clone(), right.id.clone()],
            "Merged".into(),
            vec![],
            None,
        )
        .unwrap();
    assert_eq!(
        store.revision_history(&left.id, None).unwrap().heads,
        vec![merge.id.clone()]
    );
    assert_eq!(store.feed(None, false, None).unwrap().posts[0], merge);
    assert_eq!(
        fs::read(store.post_path(&original.id).unwrap()).unwrap(),
        before
    );
    assert_eq!(store.get(&left.id).unwrap().unwrap(), left);
    assert_eq!(
        library::relative_path(&merge, true),
        library::relative_path(&merge, false)
    );
    assert!(
        store
            .post_path(&merge.id)
            .unwrap()
            .ends_with(format!("{}/{}.mdt", original.id, merge.id))
    );
    let altered = merge
        .to_markdown()
        .unwrap()
        .replace(&original.id, &"f".repeat(64));
    assert!(Document::from_markdown(&altered).is_err());
    drop(store);
    fs::remove_file(dir.path().join("mdt.sqlite")).unwrap();
    let restored = Store::open(dir.path()).unwrap();
    assert_eq!(
        restored.revision_history(&original.id, None).unwrap().heads,
        vec![merge.id]
    );
    assert_eq!(restored.public_page(0).unwrap().posts.len(), 4);
}

#[test]
fn missing_ancestors_resolve_in_any_order_and_private_edits_do_not_hide_public_versions() {
    let key = Identity::from_seed([21; 32]);
    let original = Document::create(&key, "Author", "Root".into(), None, None).unwrap();
    let first = Document::create_revision(
        &key,
        "Author",
        "First".into(),
        &original,
        vec![original.id.clone()],
        vec![],
    )
    .unwrap();
    let second = Document::create_revision(
        &key,
        "Author",
        "Second".into(),
        &original,
        vec![first.id.clone()],
        vec![],
    )
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("author.key"), [21; 32]).unwrap();
    let store = Store::open(dir.path()).unwrap();
    store
        .import_document(&second.to_markdown().unwrap())
        .unwrap();
    assert_eq!(
        store.revision_history(&second.id, None).unwrap().versions[0].status,
        "pending"
    );
    assert!(store.feed(None, false, None).unwrap().posts.is_empty());
    assert!(store.make_public(&second.id).is_err());
    store.receive_public(&original).unwrap();
    store
        .import_document(&first.to_markdown().unwrap())
        .unwrap();
    assert_eq!(
        store.revision_history(&second.id, None).unwrap().heads,
        vec![second.id.clone()]
    );
    assert_eq!(store.feed(None, false, None).unwrap().posts[0], second);
    let catalog = Catalog::open(dir.path()).unwrap();
    assert_eq!(
        catalog.search(Query::default(), false).unwrap().posts[0].id,
        original.id
    );
    assert_eq!(
        catalog
            .history(&original.id, false, None)
            .unwrap()
            .versions
            .len(),
        1
    );
    assert!(catalog.history(&second.id, false, None).is_err());
    assert_eq!(
        catalog.search(Query::default(), true).unwrap().posts[0].id,
        second.id
    );
    // Sharing a child never implicitly publishes its private ancestors.
    assert!(store.make_public(&second.id).is_err());
    assert_eq!(store.public_page(0).unwrap().posts.len(), 1);
    store.make_public(&first.id).unwrap();
    store.make_public(&second.id).unwrap();
    assert_eq!(store.public_page(0).unwrap().posts.len(), 3);
    assert_eq!(
        catalog.search(Query::default(), false).unwrap().posts[0].id,
        second.id
    );
}

#[test]
fn unauthorized_or_cross_root_claims_never_supersede_legitimate_posts() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    let victim = store.publish("Victim's original".into(), None).unwrap();
    let attacker = Identity::from_seed([22; 32]);
    let their_root =
        Document::create(&attacker, "Attacker", "Their root".into(), None, None).unwrap();
    let mut fake = Document::create_revision(
        &attacker,
        "Attacker",
        "Claim".into(),
        &their_root,
        vec![victim.id.clone()],
        vec![],
    )
    .unwrap();
    fake.metadata.revision.as_mut().unwrap().root = victim.id.clone();
    resign(&mut fake, &attacker);
    store.receive_public(&fake).unwrap();
    assert_eq!(
        store.revision_history(&fake.id, None).unwrap().versions[0].status,
        "invalid"
    );
    assert_eq!(
        store.revision_history(&victim.id, None).unwrap().heads,
        vec![victim.id.clone()]
    );
    assert_eq!(store.feed(None, false, None).unwrap().posts.len(), 1);
    assert!(
        store
            .revise(vec![fake.id], "Attempt".into(), vec![], None)
            .is_err()
    );
    let other = store.publish("Another original".into(), None).unwrap();
    assert!(
        store
            .revise(vec![other.id, victim.id], "Cross-root".into(), vec![], None)
            .is_err()
    );
}

#[test]
fn metadata_only_revisions_keep_the_original_file_immutable() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    let original = store.publish("Unchanged Markdown".into(), None).unwrap();
    let original_bytes = fs::read(store.post_path(&original.id).unwrap()).unwrap();
    store.set_setting("name", "Updated author label").unwrap();
    let revision = store
        .revise(
            vec![original.id.clone()],
            original.body.clone(),
            vec![],
            None,
        )
        .unwrap();
    assert_eq!(revision.body, original.body);
    assert_eq!(revision.metadata.name, "Updated author label");
    assert_ne!(revision.id, original.id);
    assert_eq!(
        revision.metadata.revision.as_ref().unwrap().parents,
        vec![original.id.clone()]
    );
    assert_eq!(
        fs::read(store.post_path(&original.id).unwrap()).unwrap(),
        original_bytes
    );
    let revision_bytes = fs::read(store.post_path(&revision.id).unwrap()).unwrap();
    assert_eq!(revision.id, hex::encode(Sha256::digest(revision_bytes)));
}
