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
fn mail_addresses_are_bound_to_the_author_and_resolve_from_compacted_posts() -> anyhow::Result<()> {
    let (_aroot, alice) = profile();
    let (_broot, bob) = profile();
    let (_croot, carol) = profile();
    let owner = bob.identity().public_key();
    let address = bob.identity().mail_address();
    assert_eq!(mdt_core::Identity::mail_author(&address)?, owner);
    assert!(mdt_core::Identity::mail_author(&owner).is_err());
    let circle = alice.save_circle(None, "friends")?;
    assert!(
        alice
            .change_member(&circle.id, &owner, "Bob", true)
            .is_err()
    );
    assert!(alice.circle_members(&circle.id)?.is_empty());

    let first = bob.publish("Hello".into(), None)?;
    bob.publish("Second".into(), None)?;
    bob.compact_proofs()?;
    alice.receive_public(&bob.get(&first.id)?.unwrap())?;
    let invite = alice.change_member(&circle.id, &owner, "Bob", true)?;
    assert!(carol.accept_circle(&invite).is_err());
    bob.accept_circle(&invite)?;
    alice.rebuild_index()?;
    assert_eq!(
        alice.circle_members(&circle.id)?,
        std::slice::from_ref(&owner)
    );
    let second = alice.save_circle(None, "another")?;
    bob.accept_circle(&alice.change_member(&second.id, &owner, "Bob", true)?)?;
    Ok(())
}

#[test]
fn public_bytes_private_membership_and_stable_ids() {
    let (_aroot, alice) = profile();
    let (_broot, bob) = profile();
    let (_croot, other) = profile();
    let circle = alice.save_circle(None, "oakland-friends").unwrap();
    assert!(alice.save_circle(None, "oakland-friends").is_err());
    let second = other.save_circle(None, "oakland-friends").unwrap();
    assert_eq!(circle.id.len(), 16);
    assert_ne!(circle.id, second.id);
    let hint = alice.owned_audience(&circle.id).unwrap();
    let post = alice.publish(hint.attach("Walk?").unwrap(), None).unwrap();
    let invite = alice
        .circle_invitation(&circle.id, &bob.identity().mail_address(), true)
        .unwrap();
    assert!(
        !post
            .to_markdown()
            .unwrap()
            .contains(&bob.identity().public_key())
    );
    assert!(other.accept_circle(&invite).is_err());
    let mut tampered: serde_json::Value = serde_json::from_str(&invite).unwrap();
    tampered["revision"] = 999.into();
    assert!(bob.accept_circle(&tampered.to_string()).is_err());
    assert!(!invite.contains("oakland-friends"));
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
    let renamed = alice.save_circle(Some(&circle.id), "east-bay").unwrap();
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
    assert_eq!(Audience::read(&post.body).unwrap().id, circle.id);
    assert!(!post.body.contains("oakland-friends"));
    assert_eq!(Audience::read(&later.body).unwrap().id, circle.id);
    assert!(!later.body.contains("east-bay"));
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
    let c = alice.save_circle(None, "friends").unwrap();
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
                .circle_invitation(&c.id, &carol.identity().mail_address(), true)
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
    let c = alice.save_circle(None, "sunday-friends").unwrap();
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
    assert!(!file.contains("sunday-friends"));
    assert!(alice.save_circle(None, "Oops\nnew directive").is_err());
}

#[test]
fn unsubscribed_posts_do_not_consume_feed_page_slots_on_upgrade() {
    let (_aroot, author) = profile();
    let (path, reader) = profile();
    let c = author.save_circle(None, "neighbors").unwrap();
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

#[test]
fn circle_addresses_and_public_tags_stay_independent() {
    let (_root, author) = profile();
    let circle = author
        .save_named_circle(None, "engineers", "crs.land")
        .unwrap();
    let address = "crs.land/o/engineers";
    let audience = author.owned_audience(address).unwrap();
    let post = author
        .publish(audience.attach("Lunch?").unwrap(), None)
        .unwrap();
    assert_eq!(Audience::read(&post.body).unwrap().id, circle.id);
    assert!(!post.to_markdown().unwrap().contains("engineers"));
    assert!(author.directory().unwrap().tags.is_empty());

    let hashtag = format!("#{address}");
    assert!(author.owned_audience(&hashtag).is_err());
    let public = author.publish(hashtag, None).unwrap();
    assert!(Audience::read(&public.body).is_none());
    assert_eq!(author.directory().unwrap().tags, vec![(address.into(), 1)]);
}

#[test]
fn private_addresses_are_unique_per_creator_and_copied_rosters_are_independent() {
    let (_a, alice) = profile();
    let (_b, bob) = profile();
    let (_c, chris) = profile();
    for invalid in [
        "",
        "Engineers",
        "a/b",
        "-a",
        "a-",
        "a--b",
        "two words",
        "a_b",
        &"x".repeat(64),
    ] {
        assert!(alice.save_circle(None, invalid).is_err());
    }
    let a = alice
        .save_named_circle(None, "engineers", "crs.land")
        .unwrap();
    let b = bob
        .save_named_circle(None, "engineers", "bob.test")
        .unwrap();
    let to_chris = |store: &Store, id: &str| {
        chris
            .accept_circle(
                &store
                    .circle_invitation(id, &chris.identity().mail_address(), true)
                    .unwrap(),
            )
            .unwrap()
    };
    to_chris(&alice, &a.id);
    to_chris(&bob, &b.id);
    for address in [
        "crs.land/o/engineers",
        "https://CRS.land/o/engineers/?ref=site#about",
        "crs.land/engineers",
        &format!("{}/o/engineers", a.owner),
        &a.id,
    ] {
        assert_eq!(chris.owned_audience(address).unwrap().id, a.id, "{address}");
    }
    assert_eq!(
        chris.owned_audience("bob.test/o/engineers").unwrap().id,
        b.id
    );
    for unrelated in [
        "https://crs.land/engineers",
        "https://crs.land/about",
        "https://crs.land/o/",
        "crs.land/o/engineers/notes",
        "other.test/o/engineers",
    ] {
        assert!(chris.owned_audience(unrelated).is_err(), "{unrelated}");
    }
    let union = chris.save_circle(None, "engineers-together").unwrap();
    chris
        .copy_circle_members(&union.id, &a.owner, &a.id)
        .unwrap();
    chris
        .copy_circle_members(&union.id, &b.owner, &b.id)
        .unwrap();
    assert_eq!(chris.circle_members(&union.id).unwrap().len(), 2);
    chris.change_member(&union.id, &a.owner, "", false).unwrap();
    assert_eq!(
        chris
            .circles()
            .unwrap()
            .iter()
            .find(|c| c.id == a.id)
            .unwrap()
            .members
            .len(),
        2
    );
    assert_eq!(chris.circle_members(&union.id).unwrap().len(), 1);
}

#[test]
fn earlier_local_rosters_keep_their_ids_and_members_without_sending_mail() {
    let (dir, alice) = profile();
    let owner = alice.identity().public_key();
    let member = mdt_core::Identity::generate();
    let bob = member.public_key();
    let id = "K3yq7mV2_nP8sW4x";
    drop(alice);
    let db = rusqlite::Connection::open(dir.path().join("mdt.sqlite")).unwrap();
    db.execute(
        "INSERT INTO circles VALUES(?,?,?,0,1)",
        [owner.as_str(), id, "East Bay"],
    )
    .unwrap();
    db.execute("INSERT INTO circle_members VALUES(?,?,7,1)", [id, &bob])
        .unwrap();
    drop(db);
    let alice = Store::open(dir.path()).unwrap();
    let c = alice.circles().unwrap().pop().unwrap();
    assert!(c.admin);
    assert_eq!(c.label, "east-bay");
    assert_eq!(c.id, id);
    assert_eq!(alice.circle_members(id).unwrap(), vec![bob]);
    assert!(alice.pending_circle_mail().unwrap().is_empty());
    assert!(alice.save_circle(Some(id), "east-bay-friends").is_err());
    alice
        .change_member(id, &member.mail_address(), "", true)
        .unwrap();
    alice.save_circle(Some(id), "east-bay-friends").unwrap();
    assert!(
        alice
            .pending_circle_mail()
            .unwrap()
            .iter()
            .all(|m| m.revision > 7)
    );
}
