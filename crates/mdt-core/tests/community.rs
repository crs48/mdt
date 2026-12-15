use mdt_core::{Store, community::Reason};
use tempfile::{TempDir, tempdir};
fn user() -> (TempDir, Store) {
    let dir = tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    (dir, store)
}
fn key(s: &Store) -> String {
    s.identity().membership_key()
}
fn join(a: &Store, b: &Store) {
    let invite = a.community_invite(&key(b)).unwrap();
    b.community_accept(&invite, &a.community_status().unwrap().root)
        .unwrap();
    pull(a, b);
}
fn pull(a: &Store, b: &Store) {
    a.community_merge(b.community_graph().unwrap().unwrap())
        .unwrap();
}
#[test]
fn offline_invites_are_bound_to_root_recipient_and_slot() {
    let (dir, a) = user();
    let (_b, b) = user();
    let (_c, c) = user();
    assert!(b.community_invite(&key(&c)).is_err());
    a.community_found().unwrap();
    assert!(a.community_invite(&"0".repeat(64)).is_err());
    let code = a.community_invite(&key(&b)).unwrap();
    assert!(code.starts_with("# MDT invitation v2"));
    assert!(
        b.community_accept(&code.replace("Slot: 0", "Slot: 1"), &key(&a))
            .is_err()
    );
    assert_eq!(code, a.community_invite(&key(&b)).unwrap());
    assert!(c.community_accept(&code, &key(&a)).is_err());
    assert!(b.community_accept(&code, &key(&c)).is_err());
    assert!(
        b.community_accept(&code.replace("\"slot\":0", "\"slot\":1"), &key(&a))
            .is_err()
    );
    assert!(b.community_status().unwrap().root.is_empty());
    drop(a);
    let a = Store::open(dir.path()).unwrap();
    assert_eq!(a.community_status().unwrap().available, 1);
    join(&a, &b);
    join(&b, &c);
    assert_eq!(c.community_status().unwrap().members.len(), 3);
    assert!(a.community_status().unwrap().pending.is_empty());
    assert!(b.community_accept(&code, &key(&a)).is_ok());
    let (_d, d) = user();
    d.community_found().unwrap();
    assert!(
        a.community_merge(d.community_graph().unwrap().unwrap())
            .is_err()
    );
}
#[test]
fn rewards_require_distinct_members_and_survive_forwarding() {
    let (_a, a) = user();
    let (_b, b) = user();
    let (_c, c) = user();
    let (_d, d) = user();
    let (_e, e) = user();
    a.community_found().unwrap();
    join(&a, &b);
    join(&a, &c);
    join(&c, &d);
    assert!(a.community_invite(&key(&e)).is_err());
    for reason in [Reason::Seeding, Reason::Reply, Reason::Reply] {
        b.community_thank(&key(&a), reason).unwrap();
    }
    pull(&a, &b);
    assert_eq!(a.community_status().unwrap().contributors, 1);
    c.community_thank(&key(&a), Reason::Reply).unwrap();
    pull(&a, &c);
    assert_eq!(a.community_status().unwrap().available, 0);
    d.community_thank(&key(&a), Reason::Seeding).unwrap();
    pull(&a, &d);
    assert_eq!(a.community_status().unwrap().available, 1);
    join(&a, &e);
    assert_eq!(e.community_status().unwrap().members.len(), 5);
}
#[test]
fn independent_endorsements_preserve_access_when_a_slot_is_spent_twice() {
    let (dir, a) = user();
    let (_b, b) = user();
    let (_c, c) = user();
    let (_d, d) = user();
    a.community_found().unwrap();
    let other = tempdir().unwrap();
    std::fs::copy(
        dir.path().join("author.key"),
        other.path().join("author.key"),
    )
    .unwrap();
    let fork = Store::open(other.path()).unwrap();
    fork.community_found().unwrap();
    join(&a, &b);
    join(&fork, &c);
    join(&a, &d);
    join(&d, &b);
    pull(&a, &fork);
    pull(&a, &d);
    pull(&fork, &a);
    let status = a.community_status().unwrap();
    assert_eq!(status.members, fork.community_status().unwrap().members);
    assert_eq!(status.conflicts, 1);
    assert!(status.members.contains(&key(&b)));
    assert!(!status.members.contains(&key(&c)));
}

#[test]
fn only_likes_on_member_replies_earn_credit_and_outsiders_stay_in_explore() {
    let (_a, a) = user();
    let (_b, b) = user();
    let (_c, c) = user();
    a.community_found().unwrap();
    join(&a, &b);
    let original = b.publish("An idea".into(), None).unwrap();
    let reply = b
        .publish("More detail".into(), Some(original.id.clone()))
        .unwrap();
    for post in [&original, &reply] {
        a.receive_public(post).unwrap();
    }
    a.receive_public(&c.publish("Outside".into(), None).unwrap())
        .unwrap();
    let page = a
        .community_page(None, |cursor| a.feed(cursor, false, None))
        .unwrap();
    assert_eq!(page.posts.len(), 2);
    let like = |post: &mdt_core::Document| {
        a.publish(
            format!(
                "[Like](mdt://post/{}/{}/{})",
                post.id,
                b.identity().public_key(),
                post.id
            ),
            None,
        )
        .unwrap();
    };
    like(&original);
    pull(&b, &a);
    assert_eq!(b.community_status().unwrap().contributors, 0);
    like(&reply);
    pull(&b, &a);
    assert_eq!(b.community_status().unwrap().contributors, 1);
    a.block(&b.identity().public_key()).unwrap();
    assert!(
        a.community_page(None, |cursor| a.feed(cursor, false, None))
            .unwrap()
            .posts
            .iter()
            .all(|p| p.metadata.author != b.identity().public_key())
    );
}

#[test]
fn incomplete_profile_cannot_reset_spent_slots() {
    let (dir, founder) = user();
    founder.community_found().unwrap();
    founder
        .reserve_bluesky(
            "did:plc:aaaaaaaaaaaaaaaaaaaaaaaa",
            "did:plc:bbbbbbbbbbbbbbbbbbbbbbbb",
            "guest.test",
        )
        .unwrap();
    drop(founder);
    let path = dir.path().join("community.json");
    let mut state: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    state
        .as_object_mut()
        .unwrap()
        .remove("reservations")
        .unwrap();
    std::fs::write(path, serde_json::to_vec(&state).unwrap()).unwrap();
    let reopened = Store::open(dir.path()).unwrap();
    assert!(reopened.community_status().is_err());
}

#[test]
fn every_graph_receipt_requires_a_hybrid_proof() {
    let (_a, founder) = user();
    let (_b, guest) = user();
    founder.community_found().unwrap();
    join(&founder, &guest);
    guest
        .community_thank(&key(&founder), Reason::Seeding)
        .unwrap();
    let graph = serde_json::to_value(guest.community_graph().unwrap().unwrap()).unwrap();
    for field in [
        "/edges/0/offer/signature",
        "/edges/0/acceptance",
        "/thanks/0/signature",
    ] {
        let mut bad = graph.clone();
        let signature = bad.pointer_mut(field).unwrap();
        assert_eq!(signature.as_str().unwrap().len(), 5104);
        *signature = serde_json::json!(guest.identity().sign(b"classical"));
        assert!(
            founder
                .community_merge(serde_json::from_value(bad).unwrap())
                .is_err()
        );
    }
    assert_eq!(founder.community_status().unwrap().contributors, 0);
    pull(&founder, &guest);
    assert_eq!(founder.community_status().unwrap().contributors, 1);
}
