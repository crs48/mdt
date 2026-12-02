use mdt_core::{Document, Store, circles::Audience};

fn profile() -> (tempfile::TempDir, Store) {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    (root, store)
}
fn in_feed(store: &Store, post: &Document) -> bool {
    store
        .feed(None, false, None)
        .unwrap()
        .posts
        .iter()
        .any(|p| p.id == post.id)
}

#[test]
fn public_bytes_private_membership_and_stable_ids() {
    let (_aroot, alice) = profile();
    let (_broot, bob) = profile();
    let (_croot, other) = profile();
    let circle = alice.save_circle(None, "Oakland Friends").unwrap();
    let second = alice.save_circle(None, "Oakland Friends").unwrap();
    assert_eq!(circle.id.len(), 16);
    assert_ne!(circle.id, second.id);
    let hint = alice.owned_audience(&circle.id).unwrap();
    let post = alice.publish(hint.attach("Walk?").unwrap(), None).unwrap();
    let invite = alice
        .circle_invitation(&circle.id, &bob.identity().public_key(), true)
        .unwrap();
    assert!(
        !post
            .to_markdown()
            .unwrap()
            .contains(&bob.identity().public_key())
    );
    assert!(other.accept_circle(&invite).is_err());
    assert!(
        bob.accept_circle(&invite.replace("Oakland", "Elsewhere"))
            .is_err()
    );
    bob.receive_public(&post).unwrap();
    assert!(!in_feed(&bob, &post));
    assert_eq!(bob.get(&post.id).unwrap(), Some(post.clone()));
    assert_eq!(bob.public_page(0).unwrap().posts, vec![post.clone()]);
    bob.accept_circle(&invite).unwrap();
    assert!(in_feed(&bob, &post));
    let impostor = other
        .publish(hint.attach("Another author reused the ID").unwrap(), None)
        .unwrap();
    bob.receive_public(&impostor).unwrap();
    assert!(!in_feed(&bob, &impostor));
    let renamed = alice.save_circle(Some(&circle.id), "East Bay").unwrap();
    assert_eq!(renamed.id, circle.id);
    let later = alice
        .publish(
            alice
                .owned_audience(&circle.id)
                .unwrap()
                .attach("Tomorrow?")
                .unwrap(),
            None,
        )
        .unwrap();
    bob.receive_public(&later).unwrap();
    assert!(in_feed(&bob, &later));
    assert_eq!(Audience::read(&post.body).unwrap().label, "Oakland Friends");
    assert_eq!(Audience::read(&later.body).unwrap().label, "East Bay");
    bob.rebuild_index().unwrap();
    assert!(in_feed(&bob, &later));
    alice.rebuild_index().unwrap();
    assert_eq!(
        alice.circle_members(&circle.id).unwrap(),
        vec![bob.identity().public_key()]
    );
    let remove = alice
        .circle_invitation(&circle.id, &bob.identity().public_key(), false)
        .unwrap();
    bob.accept_circle(&remove).unwrap();
    bob.accept_circle(&invite).unwrap();
    assert!(!in_feed(&bob, &later));
    assert!(bob.get(&later.id).unwrap().is_some());
}

#[test]
fn signed_reply_chains_resolve_in_reverse_and_edits_keep_the_circle() {
    let (_aroot, alice) = profile();
    let (_broot, bob) = profile();
    let (_croot, carol) = profile();
    let c = alice.save_circle(None, "Friends").unwrap();
    let post = alice
        .publish(
            alice
                .owned_audience(&c.id)
                .unwrap()
                .attach("Walk?")
                .unwrap(),
            None,
        )
        .unwrap();
    bob.receive_public(&post).unwrap();
    let reply = bob.publish("Yes".into(), Some(post.id.clone())).unwrap();
    assert_eq!(Audience::read(&reply.body).unwrap().id, c.id);
    let revision = bob
        .revise(vec![reply.id.clone()], "Yes, at six".into(), vec![], None)
        .unwrap();
    // A pre-circle reader can still sign a plain Markdown reply to this thread.
    let legacy = Document::create(
        bob.identity(),
        "Bob",
        "Me too".into(),
        Some(revision.id.clone()),
        None,
    )
    .unwrap();
    carol
        .accept_circle(
            &alice
                .circle_invitation(&c.id, &carol.identity().public_key(), true)
                .unwrap(),
        )
        .unwrap();
    for doc in [&legacy, &revision, &reply] {
        carol.receive_public(doc).unwrap();
    }
    assert!(carol.feed(None, false, None).unwrap().posts.is_empty());
    carol.receive_public(&post).unwrap();
    assert!(in_feed(&carol, &legacy));
    assert!(in_feed(&carol, &revision));
    assert!(!in_feed(&carol, &reply));
    carol.unsubscribe_circle(&c.owner, &c.id).unwrap();
    assert!(carol.feed(None, false, None).unwrap().posts.is_empty());
    assert!(carol.post_audience(&legacy.id).unwrap().is_some());
}

#[test]
fn encoding_is_optional_bounded_and_signed() {
    let (_root, alice) = profile();
    let c = alice.save_circle(None, "日曜日 \"friends\" --> x").unwrap();
    let hint = alice.owned_audience(&c.id).unwrap();
    let body = hint.attach("Post").unwrap();
    assert_eq!(body.lines().next().unwrap().matches("-->").count(), 1);
    assert_eq!(Audience::read(&body), Some(hint.clone()));
    let extended = body.replacen("{", "{\"new_field\":42,", 1);
    assert_eq!(Audience::read(&extended), Some(hint));
    assert!(Audience::read(&format!("Example\n{body}")).is_none());
    let doc = alice.publish(body, None).unwrap();
    let file = doc.to_markdown().unwrap();
    assert_eq!(Document::from_markdown(&file).unwrap(), doc);
    assert!(Document::from_markdown(&file.replace(&c.id, "X3yq7mV2_nP8sW4x")).is_err());
    assert!(Document::from_markdown(&file.replace("friends", "visitors")).is_err());
    assert!(alice.save_circle(None, "Oops\nnew directive").is_err());
}

#[test]
fn unsubscribed_posts_do_not_consume_feed_page_slots_on_upgrade() {
    let (_aroot, author) = profile();
    let (path, reader) = profile();
    let c = author.save_circle(None, "Neighbors").unwrap();
    let scoped = author
        .owned_audience(&c.id)
        .unwrap()
        .attach("Local invite")
        .unwrap();
    for i in 0..55 {
        for body in [format!("Public {i}"), scoped.clone()] {
            let doc = Document::create(author.identity(), "Author", body, None, None).unwrap();
            reader.receive_public(&doc).unwrap();
        }
    }
    drop(reader);
    // Simulate a populated pre-circle index. Opening it must route retained
    // files too, without requiring a resync or changing publication state.
    rusqlite::Connection::open(path.path().join("mdt.sqlite"))
        .unwrap()
        .execute_batch("DROP TABLE post_audiences")
        .unwrap();
    let reader = Store::open(path.path()).unwrap();
    let first = reader.feed(None, false, None).unwrap();
    assert_eq!(first.posts.len(), 50);
    let second = reader.feed(Some(first.next.unwrap()), false, None).unwrap();
    assert_eq!(second.posts.len(), 5);
    assert!(second.next.is_none());
    assert!(
        first
            .posts
            .iter()
            .chain(second.posts.iter())
            .all(|p| p.body.starts_with("Public "))
    );
}
