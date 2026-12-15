use mdt_core::Store;

#[test]
fn pins_scrolling_and_rechecks_eligibility_across_windows() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::open(dir.path())?;
    // Give history an earlier timestamp so ID tie breaks cannot push the new post out of the window.
    for i in 0..7 {
        store.import_source_with_media(
            format!("post {i}"),
            mdt_core::Source {
                platform: "bluesky".into(),
                account: "alice.example".into(),
                post_id: i.to_string(),
                url: format!("https://example.org/{i}"),
                created_at: "2025-01-01T00:00:00Z".into(),
            },
            vec![],
            1_735_689_600,
        )?;
    }
    let plan = r#"[1,"following",3,[["boost","crs.land/o/music",5],["take",2]]]"#;
    let saved = store.apply_morning("default", plan)?;
    assert!(store.apply_morning("default", plan).is_err());
    let (first, details) = store.morning_page(None)?;
    assert_eq!(first.posts.len(), 2);
    let new = store.publish("new #crs.land/o/music".into(), None)?;
    let status = store.morning_status(&[])?;
    assert_ne!(status.generation, details.generation);
    assert_eq!(status.first[0], new.id);
    let mut seen = std::collections::BTreeSet::new();
    let mut page = first;
    loop {
        for item in page.posts {
            assert_ne!(item.id, new.id);
            assert!(seen.insert(item.id));
        }
        let Some(next) = page.next else { break };
        let replay = store.morning_page(Some(next.clone()))?.0;
        page = store.morning_page(Some(next))?.0;
        assert_eq!(page.posts, replay.posts);
    }
    assert_eq!(seen.len(), 7);
    let (refreshed, why) = store.morning_page(None)?;
    assert_eq!(refreshed.posts[0].id, new.id);
    assert_eq!(why.entries[0].score, 5);
    let cursor = refreshed.next.unwrap();
    let hidden = store.morning_page(Some(cursor.clone()))?.0.posts[0]
        .id
        .clone();
    store.withdraw(&hidden, String::new())?;
    assert!(
        store
            .morning_page(Some(cursor))?
            .0
            .posts
            .iter()
            .all(|p| p.id != hidden)
    );
    assert_eq!(
        store.morning_status(std::slice::from_ref(&hidden))?.removed,
        vec![hidden]
    );
    drop(store);
    let reopened = Store::open(dir.path())?;
    assert_eq!(reopened.morning_recipe()?.revision, saved.revision);
    let old = saved.previous.unwrap();
    let preview = reopened.compare_morning(&saved.revision, &old)?;
    assert_eq!(preview.evaluated, 7);
    assert_eq!(preview.current.len(), 3);
    assert_eq!(preview.proposed.len(), 7);
    reopened.apply_morning(&saved.revision, &old)?;
    assert_eq!(reopened.morning_recipe()?.plan, old);
    Ok(())
}

#[test]
fn cache_invalidation_follows_visibility_not_drafts() -> anyhow::Result<()> {
    let a = tempfile::tempdir()?;
    let b = tempfile::tempdir()?;
    let writer = Store::open(a.path())?;
    let reader = Store::open(b.path())?;
    let author = writer.identity().public_key();
    let post = writer.publish("A song #crs.land/o/music".into(), None)?;
    reader.receive_public(&post)?;
    let (empty, version) = reader.morning_page(None)?;
    assert!(empty.posts.is_empty());
    reader.set_setting("draft", "private")?;
    assert_eq!(reader.morning_status(&[])?.generation, version.generation);
    reader.follow(&author, "Nicki", true)?;
    assert_eq!(reader.morning_page(None)?.0.posts, vec![post.clone()]);
    reader.block(&author)?;
    assert_eq!(
        reader
            .morning_status(std::slice::from_ref(&post.id))?
            .removed,
        vec![post.id]
    );
    assert!(reader.morning_page(None)?.0.posts.is_empty());
    Ok(())
}

#[test]
fn draft_preview_ranks_without_applying() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::open(dir.path())?;
    let art = store.publish("Studio #crs.land/o/art".into(), None)?;
    let music = store.publish("Listen #crs.land/o/music".into(), None)?;
    let draft = r#"[1,"following",100,[["boost","crs.land/o/art",5],["take",1]]]"#;
    let (diff, posts) = store.preview_morning("default", draft)?;
    assert_eq!(diff.proposed[0].id, art.id);
    assert_eq!(posts.len(), 1);
    assert_eq!(posts[0].id, art.id);
    assert_eq!(store.morning_page(None)?.0.posts[0].id, music.id);
    store.withdraw(&art.id, String::new())?;
    assert_eq!(store.preview_morning("default", draft)?.1[0].id, music.id);
    assert!(store.preview_morning("stale", draft).is_err());
    Ok(())
}

#[test]
fn reciprocal_requires_public_replies_both_ways_and_rechecks_visibility() -> anyhow::Result<()> {
    use mdt_core::morning::{agent_morning, validate_plan};
    let a = tempfile::tempdir()?;
    let b = tempfile::tempdir()?;
    let viewer = Store::open(a.path())?;
    let other = Store::open(b.path())?;
    let author = other.identity().public_key();
    viewer.follow(&author, "Partner", true)?;
    let plan = r#"[1,"following",20,[["boost","reciprocal",4],["take",20]]]"#;
    validate_plan(plan)?;
    assert!(validate_plan(&plan.replace("reciprocal", "mutual")).is_err());
    let original = agent_morning(a.path())?;
    assert_eq!(original["revision"], "default");
    let post = other.publish("Unrelated post".into(), None)?;
    viewer.receive_public(&post)?;
    let mine = viewer.publish("Responding".into(), Some(post.id.clone()))?;
    other.receive_public(&mine)?;
    let own = viewer.publish("My own reply".into(), Some(mine.id.clone()))?;
    // A local import and a public reply in a circle both point back to us.
    // Neither is evidence of a two-way public conversation.
    let imported = other.publish("Private import".into(), Some(mine.id.clone()))?;
    viewer.import_document(&imported.to_markdown()?)?;
    let circle = mdt_core::circles::Audience {
        id: "AAAAAAAAAAAAAAAA".into(),
    };
    let root = viewer.publish(circle.attach("Circle post")?, None)?;
    other.receive_public(&root)?;
    let circle_reply = other.publish("Circle answer".into(), Some(root.id.clone()))?;
    viewer.receive_public(&circle_reply)?;
    let before = viewer.compare_morning("default", plan)?;
    assert!(before.proposed.iter().all(|entry| entry.score == 0));
    let theirs = other.publish("Answer".into(), Some(mine.id.clone()))?;
    viewer.receive_public(&theirs)?;
    let preview = viewer.compare_morning("default", plan)?;
    // Ranking changes all of the partner's already eligible posts. It does
    // not change the underlying Following feed's local visibility policy.
    assert!(
        preview
            .proposed
            .iter()
            .any(|e| e.id == theirs.id && e.score == 4)
    );
    assert!(
        preview
            .proposed
            .iter()
            .any(|e| e.id == post.id && e.score == 4)
    );
    assert!(
        preview
            .proposed
            .iter()
            .any(|e| e.id == own.id && e.score == 0)
    );
    assert_eq!(original, agent_morning(a.path())?);
    let saved = viewer.apply_morning("default", plan)?;
    let config = agent_morning(a.path())?;
    assert_eq!(config["revision"], saved.revision);
    assert_eq!(config["plan"], plan);
    assert!(config.get("previous").is_none());
    let (_, ranked) = viewer.morning_page(None)?;
    assert_eq!(ranked.entries[0].reasons, ["reciprocal +4"]);
    viewer.receive_public(&other.withdraw(&theirs.id, String::new())?.0)?;
    let (_, updated) = viewer.morning_page(None)?;
    assert_ne!(updated.generation, ranked.generation);
    assert!(
        updated
            .entries
            .iter()
            .all(|e| e.score == 0 && e.id != theirs.id)
    );
    viewer.block(&author)?;
    assert!(
        viewer
            .morning_page(None)?
            .0
            .posts
            .iter()
            .all(|p| p.metadata.author != author)
    );
    Ok(())
}
