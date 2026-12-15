use mdt_core::{
    Document, Store,
    catalog::{Catalog, Query},
    questions::{Interaction, OptionLabel, Prompt},
};

#[test]
fn catalog_reads_and_search_preserve_interactions_and_reply_links() -> anyhow::Result<()> {
    let root = tempfile::tempdir()?;
    let store = Store::open(root.path())?;
    let question = store.publish_question_post(
        "Pick one".into(),
        None,
        Interaction::Question(Prompt {
            prompt: "Pick one".into(),
            scope: "independent".into(),
            reuse_of: None,
            v: 1,
            mode: "single".into(),
            options: [("a", "Art"), ("b", "Books")]
                .into_iter()
                .map(|(id, label)| OptionLabel {
                    id: id.into(),
                    label: label.into(),
                })
                .collect(),
        }),
        "poll",
    )?;
    let report = store.publish_poll_report(&question.id, "report")?;
    let catalog = Catalog::open(root.path())?;
    let page = catalog.search(Query::default(), false)?;
    assert_eq!(page.posts.len(), 2);
    for document in [question, report] {
        let item = catalog.read(&document.id, false)?.unwrap();
        let found = page.posts.iter().find(|p| p.id == document.id).unwrap();
        for entry in [&item, found] {
            assert_eq!(entry.reply_to, document.metadata.reply_to);
            assert_eq!(entry.interaction, document.metadata.interaction);
        }
    }
    Ok(())
}

#[test]
fn catalog_pages_stop_at_the_byte_budget_without_skipping_entries() -> anyhow::Result<()> {
    let root = tempfile::tempdir()?;
    let store = Store::open(root.path())?;
    let mut ids = Vec::new();
    for _ in 0..23 {
        // Each four-kilobyte excerpt occupies 24,000 bytes after JSON escaping.
        ids.push(store.publish("\u{1}".repeat(4000), None)?.id);
    }
    let catalog = Catalog::open(root.path())?;
    let query = Query {
        limit: Some(50),
        ..Default::default()
    };
    let first = catalog.search(query.clone(), false)?;
    assert!(first.next.is_some());
    assert!(serde_json::to_vec(&first)?.len() <= mdt_core::document::MAX_FILE + 1024);
    let second = catalog.search(
        Query {
            cursor: first.next,
            ..query
        },
        false,
    )?;
    assert!(second.next.is_none());
    let mut found: Vec<_> = first
        .posts
        .into_iter()
        .chain(second.posts)
        .map(|p| p.id)
        .collect();
    ids.sort();
    found.sort();
    assert_eq!(found, ids);
    Ok(())
}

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
