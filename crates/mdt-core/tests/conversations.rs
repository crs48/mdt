use mdt_core::{Document, Reaction, Store};
use tempfile::tempdir;

#[test]
fn public_likes_are_signed_unique_reversible_and_rebuildable() {
    let a = tempdir().unwrap();
    let b = tempdir().unwrap();
    let alice = Store::open(a.path()).unwrap();
    let bob = Store::open(b.path()).unwrap();
    let post = alice.publish("A question".into(), None).unwrap();
    bob.receive_public(&post).unwrap();
    let ids = vec![post.id.clone()];
    let count = |s: &Store| s.reactions(&ids).unwrap()[&post.id].likes;
    let like = bob
        .set_reaction(&post.id, Reaction::Like, true)
        .unwrap()
        .remove(0);
    assert!(
        bob.set_reaction(&post.id, Reaction::Like, true)
            .unwrap()
            .is_empty()
    );
    assert!(
        bob.post_path(&like.id).unwrap().starts_with(
            bob.post_path(&post.id)
                .unwrap()
                .parent()
                .unwrap()
                .join("likes")
        )
    );
    let mut fake = like.clone();
    fake.metadata.author = post.metadata.author.clone();
    assert!(alice.receive_public(&fake).is_err());
    assert!(
        bob.public_page(0)
            .unwrap()
            .posts
            .iter()
            .any(|p| p.id == like.id)
    );
    alice.receive_public(&like).unwrap();
    assert!(alice.activity().unwrap().contains(&like));
    assert!(alice.conversation(&ids, true).unwrap().contains(&like));
    let duplicate =
        Document::create(bob.identity(), "New name", like.body.clone(), None, None).unwrap();
    alice.receive_public(&duplicate).unwrap();
    bob.receive_public(&duplicate).unwrap();
    assert_eq!(count(&alice), 1);
    alice.set_reaction(&post.id, Reaction::Like, true).unwrap();
    alice.rebuild_index().unwrap();
    assert_eq!(count(&alice), 2);
    let removed = bob.set_reaction(&post.id, Reaction::Like, false).unwrap();
    assert_eq!(removed.len(), 2);
    for notice in removed {
        alice.receive_public(&notice).unwrap();
    }
    assert_eq!(count(&alice), 1);
    assert_eq!(count(&bob), 0);
    let again = bob
        .set_reaction(&post.id, Reaction::Like, true)
        .unwrap()
        .remove(0);
    alice.receive_public(&again).unwrap();
    assert_eq!(count(&alice), 2);
    alice.block(&like.metadata.author).unwrap();
    assert_eq!(count(&alice), 1);
}
#[test]
fn thread_is_atomic_ordered_and_retryable() {
    let dir = tempdir().unwrap();
    let s = Store::open(dir.path()).unwrap();
    let publish = |parts: Vec<&str>| {
        s.publish_chain(
            parts.into_iter().map(String::from).collect(),
            None,
            vec![],
            "test",
        )
    };
    assert!(publish(vec!["first", " "]).is_err());
    assert!(s.feed(None, false, None).unwrap().posts.is_empty());
    let posts = publish(vec!["first", "second", "third"]).unwrap();
    assert_eq!(publish(vec!["first", "second", "third"]).unwrap(), posts);
    assert!(publish(vec!["changed", "second"]).is_err());
    for pair in posts.windows(2) {
        assert_eq!(pair[1].metadata.reply_to.as_ref(), Some(&pair[0].id));
    }
    let root = &posts[0].id;
    let repost = s
        .set_reaction(root, Reaction::Repost, true)
        .unwrap()
        .remove(0);
    let quote = s
        .publish(format!("[Quote](mdt://post/{root})\n\nMy take"), None)
        .unwrap();
    let related = || s.conversation(std::slice::from_ref(root), true).unwrap();
    assert!(related().contains(&quote));
    assert!(related().contains(&repost));
    assert!(related().contains(&posts[1]));
    assert!(related().contains(&posts[2]));
    let nested = s.conversation(&[posts[2].id.clone()], true).unwrap();
    assert!(nested.contains(&posts[0]) && nested.contains(&posts[1]));
    assert_eq!(
        s.reactions(std::slice::from_ref(root)).unwrap()[root].replies,
        1
    );
    assert_eq!(
        s.reactions(std::slice::from_ref(root)).unwrap()[root].reposts,
        1
    );
    s.set_reaction(root, Reaction::Repost, false).unwrap();
    assert!(!related().contains(&repost));
    s.withdraw(root, String::new()).unwrap();
    assert!(
        s.conversation(std::slice::from_ref(root), false)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn chain_media_binds_to_one_post_and_reaches_peer_in_order() {
    let a = tempdir().unwrap();
    let b = tempdir().unwrap();
    let alice = Store::open(a.path()).unwrap();
    let bob = Store::open(b.path()).unwrap();
    let path = a.path().join("notes.txt");
    std::fs::write(&path, "notes").unwrap();
    let file = alice.blobs().import(&path).unwrap();
    let posts = alice
        .publish_chain(
            vec!["first".into(), String::new(), "third".into()],
            None,
            vec![vec![], vec![file.clone()], vec![]],
            "with-files",
        )
        .unwrap();
    assert!(posts[0].metadata.attachments.is_empty());
    assert_eq!(posts[1].metadata.attachments, vec![file.clone()]);
    assert!(posts[1].body.contains(&format!("media/{}", file.hash)));
    assert!(posts[2].metadata.attachments.is_empty());
    let page = alice.public_page(0).unwrap();
    assert_eq!(page.posts, posts);
    for post in page.posts.iter().rev() {
        bob.receive_public(post).unwrap();
    }
    assert_eq!(
        bob.conversation(&[posts[0].id.clone()], true)
            .unwrap()
            .len(),
        3
    );
    assert!(!bob.blobs().available(&file));
    bob.blobs().import(&path).unwrap();
    assert!(bob.blobs().available(&file));
}

#[test]
fn signed_display_survives_peer_transfer_and_detects_edits() {
    let a = tempdir().unwrap();
    let b = tempdir().unwrap();
    let author = Store::open(a.path()).unwrap();
    let peer = Store::open(b.path()).unwrap();
    let body = r#"<!--mdt-display:{"layout":{"name":"example.org/essay","style":"article"},"cards":[{"url":"https://example.org/","title":"Original"}]}-->

**Read** [this](https://example.org/)"#;
    let post = author.publish(body.into(), None).unwrap();
    assert_eq!(post.body, body);
    let mut forged = post.clone();
    forged.body = forged.body.replace("Original", "Changed");
    assert!(peer.receive_public(&forged).is_err());
    peer.receive_public(&post).unwrap();
    assert_eq!(peer.public_page(0).unwrap().posts[0].body, body);
}

#[test]
fn shared_publication_locks_line_credits_even_after_transfer() {
    let a = tempdir().unwrap();
    let b = tempdir().unwrap();
    let author = Store::open(a.path()).unwrap();
    let peer = Store::open(b.path()).unwrap();
    let body = r#"<!--mdt-display:{"credits":{"authors":["Taylor","Noa"],"lines":[[0,1],[],[1]]}}-->

Meet at six.

Bring tea."#;
    author.set_setting("draft", "old").unwrap();
    let publish = || {
        author
            .publish_chain(vec![body.to_owned()], None, vec![vec![]], "shared")
            .unwrap()
    };
    let shared = publish().remove(0);
    assert_eq!(publish()[0].id, shared.id);
    assert!(author.setting("draft").unwrap().is_none());
    assert!(shared.is_collaborative());
    assert!(
        author
            .revise(vec![shared.id.clone()], "New text".into(), vec![], None)
            .is_err()
    );
    let mut forged = shared.clone();
    forged.body = forged.body.replace("Noa", "Eli");
    assert!(peer.receive_public(&forged).is_err());
    peer.receive_public(&shared).unwrap();
    assert_eq!(peer.public_page(0).unwrap().posts[0].body, body);
}

#[test]
fn public_bookmark_is_unique_signed_and_withdrawable() {
    let a = tempdir().unwrap();
    let b = tempdir().unwrap();
    let alice = Store::open(a.path()).unwrap();
    let bob = Store::open(b.path()).unwrap();
    let post = alice.publish("Keep this".into(), None).unwrap();
    bob.receive_public(&post).unwrap();
    let ids = vec![post.id.clone()];
    let event = bob
        .set_reaction(&post.id, Reaction::Bookmark, true)
        .unwrap()
        .remove(0);
    assert!(
        bob.set_reaction(&post.id, Reaction::Bookmark, true)
            .unwrap()
            .is_empty()
    );
    assert!(bob.reactions(&ids).unwrap()[&post.id].bookmarked);
    alice.receive_public(&event).unwrap();
    assert_eq!(alice.activity().unwrap()[0].id, event.id);
    let counts = alice.reactions(&ids).unwrap();
    assert_eq!(counts[&post.id].bookmarks, 1);
    assert!(!counts[&post.id].bookmarked);
    alice
        .set_reaction(&post.id, Reaction::Bookmark, true)
        .unwrap();
    assert_eq!(alice.reactions(&ids).unwrap()[&post.id].bookmarks, 2);
    let undo = bob
        .set_reaction(&post.id, Reaction::Bookmark, false)
        .unwrap()
        .remove(0);
    alice.receive_public(&undo).unwrap();
    assert_eq!(alice.reactions(&ids).unwrap()[&post.id].bookmarks, 1);
    assert_eq!(alice.reactions(&ids).unwrap()[&post.id].likes, 0);
}

#[test]
fn background_alerts_follow_arrival_and_ignore_history_replays_and_blocks() {
    let a = tempdir().unwrap();
    let b = tempdir().unwrap();
    let alice = Store::open(a.path()).unwrap();
    let bob = Store::open(b.path()).unwrap();
    let post = alice.publish("Hello".into(), None).unwrap();
    bob.receive_public(&post).unwrap();
    let reply = |s: &str| bob.publish(s.into(), Some(post.id.clone())).unwrap();
    let delayed = reply("Delayed");
    alice.receive_public(&reply("Historical")).unwrap();
    assert!(!alice.alerts_enabled().unwrap());
    alice.enable_alerts(true).unwrap();
    assert_eq!(alice.take_alerts().unwrap().count(), 0);
    alice.receive_public(&delayed).unwrap();
    alice.receive_public(&delayed).unwrap();
    alice
        .publish("My own".into(), Some(post.id.clone()))
        .unwrap();
    for kind in [Reaction::Like, Reaction::Repost, Reaction::Bookmark] {
        let event = bob.set_reaction(&post.id, kind, true).unwrap().remove(0);
        alice.receive_public(&event).unwrap();
    }
    let quote = bob
        .publish(format!("[Quote](mdt://post/{})\n\nYes", post.id), None)
        .unwrap();
    alice.receive_public(&quote).unwrap();
    alice
        .receive_public(&bob.publish("Unrelated".into(), None).unwrap())
        .unwrap();
    let batch = alice.take_alerts().unwrap();
    assert_eq!(
        (
            batch.replies,
            batch.likes,
            batch.quotes,
            batch.reposts,
            batch.bookmarks
        ),
        (1, 1, 1, 1, 1)
    );
    drop(alice);
    let alice = Store::open(a.path()).unwrap();
    assert!(alice.alerts_enabled().unwrap());
    assert_eq!(alice.take_alerts().unwrap().count(), 0);
    alice.enable_alerts(false).unwrap();
    alice.receive_public(&reply("While off")).unwrap();
    alice.enable_alerts(true).unwrap();
    alice.receive_public(&reply("Blocked")).unwrap();
    alice.block(&delayed.metadata.author).unwrap();
    assert_eq!(alice.take_alerts().unwrap().count(), 0);
}

#[test]
fn alert_delivery_respects_schedule_snooze_and_channels() {
    use mdt_core::{AlertPreferences, Alerts, DeliveryMode};
    let prefs = AlertPreferences {
        quiet: true,
        paused_until: 100,
        likes: DeliveryMode::Bell,
        reposts: DeliveryMode::Off,
        ..Default::default()
    };
    let events = || Alerts {
        replies: 1,
        likes: 2,
        reposts: 1,
        ..Default::default()
    };
    for minute in [0, 479, 1320, 1439] {
        assert_eq!(prefs.banners(events(), false, 100, minute).count(), 0);
    }
    assert_eq!(prefs.banners(events(), true, 100, 480).count(), 0);
    assert_eq!(prefs.banners(events(), false, 99, 480).count(), 0);
    assert_eq!(prefs.banners(events(), false, 100, 480).replies, 1);
    assert_eq!(prefs.banners(events(), false, 100, 1319).count(), 1);
    let day = AlertPreferences {
        start: 540,
        end: 1020,
        while_focused: true,
        ..prefs
    };
    assert_eq!(day.banners(events(), true, 101, 540).count(), 0);
    assert_eq!(day.banners(events(), true, 101, 1020).count(), 1);
}

#[test]
fn notification_filters_are_local_persistent_and_consume_muted_events() {
    use mdt_core::{AlertPreferences, DeliveryMode};
    let a = tempdir().unwrap();
    let b = tempdir().unwrap();
    let alice = Store::open(a.path()).unwrap();
    let bob = Store::open(b.path()).unwrap();
    let post = alice.publish("Question".into(), None).unwrap();
    bob.receive_public(&post).unwrap();
    let reply = |s: &str| bob.publish(s.into(), Some(post.id.clone())).unwrap();
    let prefs = AlertPreferences {
        following_only: true,
        likes: DeliveryMode::Off,
        replies: DeliveryMode::Bell,
        ..Default::default()
    };
    alice.enable_alerts(true).unwrap();
    alice.save_alert_preferences(&prefs).unwrap();
    drop(alice);
    let alice = Store::open(a.path()).unwrap();
    assert_eq!(alice.alert_preferences().unwrap(), prefs);
    assert_eq!(
        bob.alert_preferences().unwrap(),
        AlertPreferences::default()
    );
    alice.receive_public(&reply("First")).unwrap();
    assert_eq!(alice.take_alerts().unwrap().count(), 0);
    alice
        .follow(&bob.identity().public_key(), "Bob", true)
        .unwrap();
    alice.receive_public(&reply("Second")).unwrap();
    alice
        .receive_public(&bob.set_reaction(&post.id, Reaction::Like, true).unwrap()[0])
        .unwrap();
    let alerts = alice.take_alerts().unwrap();
    assert_eq!((alerts.replies, alerts.likes), (1, 0));
    alice
        .save_alert_preferences(&AlertPreferences::default())
        .unwrap();
    assert_eq!(alice.take_alerts().unwrap().count(), 0);
    assert_eq!(alice.activity().unwrap().len(), 3);
}

#[test]
fn model_credit_is_signed_separately_and_scoped_to_the_draft() {
    let root = tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    let ai = vec![mdt_core::AiCredit {
        provider: "claude".into(),
        model: Some("claude-test-2".into()),
        chat_history: Some("Me: a walk?\nVibe: Yes".into()),
        reported: true,
    }];
    let body = "Come for a walk.";
    let post = store
        .publish_with_ai(body.into(), None, vec![], None, &[], ai.clone())
        .unwrap();
    assert_eq!(post.body, body);
    assert_eq!(post.metadata.ai, ai);
    let feedback = mdt_core::FeedbackMetadata {
        version: "1.0".into(),
        area: "Desktop".into(),
        stack_trace: Some("at loadFeed".into()),
    };
    let report = store
        .publish_with_metadata(
            "Bug".into(),
            None,
            vec![],
            None,
            &[],
            vec![],
            Some(feedback.clone()),
        )
        .unwrap();
    let saved = Document::from_markdown(&report.to_markdown().unwrap()).unwrap();
    assert_eq!(saved.body, "Bug");
    assert_eq!(saved.metadata.feedback, Some(feedback));
    let mut tampered = saved;
    tampered.metadata.feedback = None;
    assert!(tampered.verify().is_err());
    assert_eq!(
        Document::from_markdown(&post.to_markdown().unwrap()).unwrap(),
        post
    );
    let peer_dir = tempdir().unwrap();
    let peer = Store::open(peer_dir.path()).unwrap();
    peer.receive_public(&post).unwrap();
    assert_eq!(peer.get(&post.id).unwrap().unwrap(), post);
    let mut fake = post.clone();
    fake.metadata.ai.clear();
    assert!(fake.verify().is_err());
    let plain = store.publish("Human".into(), None).unwrap();
    assert!(
        serde_json::to_value(&plain.metadata)
            .unwrap()
            .get("ai")
            .is_none()
    );
    let parts = vec![body.into(), "Second".into()];
    let chain = store
        .publish_chain_with_ai(
            parts.clone(),
            Some(plain.id.clone()),
            vec![],
            "key",
            ai.clone(),
        )
        .unwrap();
    assert_eq!(chain[0].metadata.ai, ai);
    assert!(chain[1].metadata.ai.is_empty());
    assert!(
        store
            .publish_chain(parts, Some(plain.id), vec![], "key")
            .is_err()
    );
    let mut invalid = ai;
    invalid[0].model = Some("/Users/private/models".into());
    assert!(
        store
            .publish_with_ai(body.into(), None, vec![], None, &[], invalid)
            .is_err()
    );
}
