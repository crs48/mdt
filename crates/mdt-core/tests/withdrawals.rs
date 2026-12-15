use mdt_core::{
    Document, Identity, Store,
    catalog::{Catalog, Query},
    outbox::Destination,
};
use std::fs;

#[test]
fn withdrawing_private_content_does_not_publish_the_content_or_notice() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    let post = Document::create(
        store.identity(),
        "Author",
        "Private imported record".into(),
        None,
        None,
    )
    .unwrap();
    store.import_document(&post.to_markdown().unwrap()).unwrap();
    let (notice, _) = store.withdraw(&post.id, String::new()).unwrap();
    assert!(store.public_page(0).unwrap().posts.is_empty());
    assert_eq!(store.get(&post.id).unwrap(), Some(post.clone()));
    assert!(store.revision_history(&post.id, None).unwrap().withdrawn);
    assert!(store.make_public(&post.id).is_err());
    // Publishing the independently signed notice is a separate explicit action.
    store.make_public(&notice.id).unwrap();
    assert_eq!(store.public_page(0).unwrap().posts, vec![notice]);
}

#[test]
fn withdrawal_suppresses_public_surfaces_and_retains_files_media_and_history() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    let media_file = dir.path().join("image.txt");
    fs::write(&media_file, "Retain these media bytes").unwrap();
    let media = store.blobs().import(&media_file).unwrap();
    let original = store
        .publish_once_to(
            "Original sensitive phrase".into(),
            None,
            vec![media.clone()],
            None,
            &[Destination {
                platform: "x".into(),
                account: "account".into(),
                payload: "{}".into(),
            }],
        )
        .unwrap();
    let revision = store
        .revise(
            vec![original.id.clone()],
            "Corrected phrase".into(),
            vec![media.clone()],
            None,
        )
        .unwrap();
    let old_path = store.post_path(&original.id).unwrap();
    let old_bytes = fs::read(&old_path).unwrap();
    let (withdrawal, replayed) = store
        .withdraw(&revision.id, "Withdrawn by its author".into())
        .unwrap();
    assert!(!replayed);
    assert_eq!(
        store
            .withdraw(&original.id, withdrawal.body.clone())
            .unwrap(),
        (withdrawal.clone(), true)
    );
    assert!(
        store
            .withdraw(&original.id, "Different reason".into())
            .is_err()
    );
    assert_eq!(fs::read(&old_path).unwrap(), old_bytes);
    assert!(
        store
            .post_path(&withdrawal.id)
            .unwrap()
            .ends_with(format!("{}/withdrawals/{}.mdt", original.id, withdrawal.id))
    );
    assert!(store.blobs().available(&media));
    assert_eq!(store.get(&original.id).unwrap(), Some(original.clone()));
    assert!(store.feed(None, false, None).unwrap().posts.is_empty());
    let catalog = Catalog::open(dir.path()).unwrap();
    for private in [false, true] {
        assert!(
            catalog
                .search(
                    Query {
                        text: "phrase".into(),
                        ..Default::default()
                    },
                    private
                )
                .unwrap()
                .posts
                .is_empty()
        );
    }
    assert!(catalog.document(&original.id, false).unwrap().is_none());
    assert_eq!(
        catalog.document(&original.id, true).unwrap(),
        Some(original.clone())
    );
    assert_eq!(
        store.public_page(0).unwrap().posts,
        vec![withdrawal.clone()]
    );
    assert_eq!(
        store
            .public_author_page(&original.metadata.author, 0)
            .unwrap()
            .posts,
        vec![withdrawal.clone()]
    );
    assert!(store.public_attachment(&media.hash).unwrap().is_none());
    assert!(store.make_public(&original.id).is_err());
    assert!(
        store
            .revise(
                vec![revision.id.clone()],
                "Resurrection".into(),
                vec![],
                None
            )
            .is_err()
    );
    let history = store.revision_history(&original.id, None).unwrap();
    assert!(history.withdrawn && history.heads.is_empty());
    assert_eq!(history.withdrawals, vec![withdrawal.id.clone()]);
    assert_eq!(history.versions.len(), 2);
    assert_eq!(
        store.social_post_outbox(&original.id).unwrap()[0].status,
        "cancelled"
    );
    assert!(
        store
            .delivery_state(&original.id, "x", "preparing", None, None)
            .is_err()
    );
    store
        .delivery_state(
            &original.id,
            "x",
            "failed",
            Some("Interrupted preparation"),
            None,
        )
        .unwrap();
    assert_eq!(
        store.social_post_outbox(&original.id).unwrap()[0].status,
        "cancelled"
    );

    let shared = store
        .publish_with_attachments("Another active post".into(), None, vec![media.clone()])
        .unwrap();
    assert!(store.public_attachment(&media.hash).unwrap().is_some());
    let (_, _) = store.withdraw(&shared.id, String::new()).unwrap();
    assert!(store.public_attachment(&media.hash).unwrap().is_none());
    let public = dir.path().join("public-export");
    assert_eq!(
        store
            .export_collection(&public, true, false)
            .unwrap()
            .documents,
        2
    );
    assert!(!public.join(format!("{}.mdt", original.id)).exists());
    let archive = dir.path().join("archive");
    assert_eq!(
        store
            .export_collection(&archive, true, true)
            .unwrap()
            .documents,
        5
    );
    assert!(archive.join(format!("{}.mdt", original.id)).is_file());

    drop(catalog);
    drop(store);
    fs::remove_file(dir.path().join("mdt.sqlite")).unwrap();
    let rebuilt = Store::open(dir.path()).unwrap();
    assert!(rebuilt.is_withdrawn(&original.id).unwrap());
    assert_eq!(rebuilt.get(&original.id).unwrap(), Some(original));
    assert!(rebuilt.feed(None, false, None).unwrap().posts.is_empty());
    assert!(rebuilt.blobs().available(&media));
}

#[test]
fn withdrawal_arrival_order_and_foreign_claims_do_not_change_authority() {
    let key = Identity::from_seed([34; 32]);
    let original = Document::create(&key, "Author", "Original".into(), None, None).unwrap();
    let revision = Document::create_revision(
        &key,
        "Author",
        "Offline edit".into(),
        &original,
        vec![original.id.clone()],
        vec![],
    )
    .unwrap();
    let withdrawal =
        Document::create_withdrawal(&key, "Author", &original.id, String::new()).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let reader = Store::open(dir.path()).unwrap();
    let foreign = Document::create_withdrawal(
        &Identity::generate(),
        "Other key",
        &original.id,
        String::new(),
    )
    .unwrap();
    reader.receive_public(&original).unwrap();
    reader.receive_public(&foreign).unwrap();
    assert!(!reader.is_withdrawn(&original.id).unwrap());
    assert_eq!(
        reader.feed(None, false, None).unwrap().posts,
        vec![original.clone()]
    );
    let mut forged = withdrawal.clone();
    forged.metadata.author = foreign.metadata.author.clone();
    assert!(reader.receive_public(&forged).is_err());
    reader.receive_public(&withdrawal).unwrap();
    assert!(reader.document_withdrawn(&revision).unwrap());
    reader.receive_public(&revision).unwrap();
    assert!(reader.feed(None, false, None).unwrap().posts.is_empty());
    assert!(reader.withdraw(&original.id, String::new()).is_err());

    let second = tempfile::tempdir().unwrap();
    // No database, receipts or original post are needed to retain the instruction.
    fs::create_dir(second.path().join("library")).unwrap();
    fs::write(
        second.path().join("library/arbitrary.bin"),
        withdrawal.to_markdown().unwrap(),
    )
    .unwrap();
    let receiver = Store::open(second.path()).unwrap();
    receiver.receive_public(&revision).unwrap();
    receiver.receive_public(&original).unwrap();
    assert!(receiver.is_withdrawn(&original.id).unwrap());
    assert!(receiver.is_withdrawn(&revision.id).unwrap());
    assert!(receiver.feed(None, false, None).unwrap().posts.is_empty());
    receiver.organize_library().unwrap();
    assert!(
        receiver
            .post_path(&withdrawal.id)
            .unwrap()
            .ends_with(format!("{}/withdrawals/{}.mdt", original.id, withdrawal.id))
    );
    let export = second.path().join("flat-archive");
    receiver.export_collection(&export, true, true).unwrap();
    for (index, file) in fs::read_dir(&export)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().is_some_and(|e| e == "mdt"))
        .enumerate()
    {
        fs::rename(file.path(), export.join(format!("renamed-{index}.txt"))).unwrap();
    }
    let third = tempfile::tempdir().unwrap();
    let restored = Store::open(third.path()).unwrap();
    let report = restored.import_collection(&export).unwrap();
    assert_eq!(report.imported, 3);
    assert!(report.diagnostics.invalid.is_empty());
    assert!(restored.is_withdrawn(&revision.id).unwrap());
    assert_eq!(restored.get(&revision.id).unwrap(), Some(revision));
    assert!(restored.feed(None, false, None).unwrap().posts.is_empty());
}

#[test]
fn withdrawal_format_is_separate_and_cannot_embed_or_retarget_content() {
    let key = Identity::from_seed([36; 32]);
    let post = Document::create(&key, "Author", "Post".into(), None, None).unwrap();
    let withdrawal = Document::create_withdrawal(&key, "Author", &post.id, String::new()).unwrap();
    assert_eq!(
        Document::from_markdown(&withdrawal.to_markdown().unwrap()).unwrap(),
        withdrawal
    );
    assert!(Document::create_withdrawal(&key, "Author", &post.id, "x".repeat(4097)).is_err());
    let mut invalid = withdrawal.clone();
    invalid.metadata.format = "mdt.post.v3".into();
    assert!(invalid.verify().is_err());
    invalid = withdrawal.clone();
    invalid.metadata.withdrawal.as_mut().unwrap().scope = "version".into();
    assert!(invalid.verify().is_err());
    invalid = withdrawal.clone();
    invalid.metadata.withdrawal.as_mut().unwrap().root = "f".repeat(64);
    assert!(invalid.verify().is_err());
    assert!(
        Document::create_revision(
            &key,
            "Author",
            "Cannot edit a notice".into(),
            &withdrawal,
            vec![withdrawal.id.clone()],
            vec![]
        )
        .is_err()
    );
}
