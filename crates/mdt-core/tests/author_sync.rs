use mdt_core::{Document, Identity, Store};

#[test]
fn author_index_seeks_filters_and_survives_rebuild_and_migration() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    let author = Identity::generate();
    let unrelated = Identity::generate();
    let mut expected = Vec::new();
    // Sparse author with unrelated events between pages.
    for i in 0..70 {
        let identity = if i % 2 == 0 { &author } else { &unrelated };
        let post = Document::create(identity, "Fixture", format!("Post {i}"), None, None).unwrap();
        store.receive_public(&post).unwrap();
        if i % 2 == 0 {
            expected.push(post.id);
        }
    }
    let private = Document::create(&author, "Fixture", "Private".into(), None, None).unwrap();
    store
        .import_document(&private.to_markdown().unwrap())
        .unwrap();
    let assert_pages = |store: &Store| {
        let first = store.public_author_page(&author.public_key(), 0).unwrap();
        assert!(first.more);
        assert_eq!(first.posts.len(), 32);
        let second = store
            .public_author_page(&author.public_key(), first.next)
            .unwrap();
        assert!(!second.more);
        assert_eq!(second.posts.len(), 3);
        assert_eq!(
            first
                .posts
                .into_iter()
                .chain(second.posts)
                .map(|p| p.id)
                .collect::<Vec<_>>(),
            expected
        );
    };
    assert_pages(&store);
    store.rebuild_index().unwrap();
    assert_pages(&store);
    drop(store);
    // Simulate an existing index predating the derived author table.
    let db = rusqlite::Connection::open(root.path().join("mdt.sqlite")).unwrap();
    db.execute_batch("DROP TRIGGER author_log_insert; DROP TRIGGER author_log_delete; DROP TRIGGER author_log_update; DROP TABLE public_author_log;").unwrap();
    drop(db);
    let store = Store::open(root.path()).unwrap();
    assert_pages(&store);
    store.block(&author.public_key()).unwrap();
    assert!(
        store
            .public_author_page(&author.public_key(), 0)
            .unwrap()
            .posts
            .is_empty()
    );
}

#[test]
fn idle_poll_and_duplicate_delivery_do_not_append_durable_state() {
    use mdt_core::store::SyncPage;
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    let post = store.publish("Existing post".into(), None).unwrap();
    let page = SyncPage {
        posts: vec![post.clone()],
        next: 1,
        more: false,
    };
    store.ingest_page("fixture", 0, &page).unwrap();
    let head = root.path().join(".mdt/state/journal/head.json");
    let before = std::fs::read(&head).unwrap();
    let empty = SyncPage {
        posts: vec![],
        next: 1,
        more: false,
    };
    for _ in 0..10 {
        assert_eq!(store.ingest_page("fixture", 1, &empty).unwrap(), 0);
        assert!(!store.receive_public(&post).unwrap());
    }
    assert_eq!(store.peer_cursor("fixture").unwrap(), 1);
    assert_eq!(std::fs::read(&head).unwrap(), before);
    drop(store);
    #[cfg(unix)]
    let inode = {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata(&head).unwrap().ino()
    };
    let reopened = Store::open(root.path()).unwrap();
    assert_eq!(reopened.get(&post.id).unwrap().unwrap(), post);
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        assert_eq!(std::fs::metadata(&head).unwrap().ino(), inode);
    }
}
