use mdt_core::{
    Document, Store,
    catalog::{Catalog, Query},
};

#[test]
fn read_only_catalog_coexists_with_app_and_respects_privacy_blocking_and_pagination() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    let a = store.publish("A public 100% post".into(), None).unwrap();
    let b = store.publish("Another public post".into(), None).unwrap();
    let private = Document::create(
        store.identity(),
        "Private",
        "Private imported text".into(),
        None,
        None,
    )
    .unwrap();
    store
        .import_document(&private.to_markdown().unwrap())
        .unwrap();
    let catalog = Catalog::open(root.path()).unwrap();
    assert_eq!(catalog.stats(false).unwrap().posts, 2);
    assert_eq!(catalog.stats(true).unwrap().posts, 3);
    assert!(catalog.read(&private.id, false).unwrap().is_none());
    assert!(catalog.read(&private.id, true).unwrap().is_some());
    let page = catalog
        .search(
            Query {
                limit: Some(1),
                ..Default::default()
            },
            false,
        )
        .unwrap();
    let next = catalog
        .search(
            Query {
                cursor: page.next,
                limit: Some(1),
                ..Default::default()
            },
            false,
        )
        .unwrap();
    assert_ne!(page.posts[0].id, next.posts[0].id);
    assert!(next.next.is_none());
    let percent = catalog
        .search(
            Query {
                text: "%".into(),
                ..Default::default()
            },
            false,
        )
        .unwrap();
    assert_eq!(percent.posts.len(), 1);
    assert_eq!(percent.posts[0].id, a.id);
    store.block(&b.metadata.author).unwrap();
    assert_eq!(catalog.stats(true).unwrap().posts, 0);
    assert!(catalog.read(&a.id, true).unwrap().is_none());
}
