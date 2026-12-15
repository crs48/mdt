use mdt_core::Store;
use tempfile::{TempDir, tempdir};
fn profile() -> (TempDir, Store) {
    let dir = tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    (dir, store)
}
const A: &str = "did:plc:aaaaaaaaaaaaaaaaaaaaaaaa";
const B: &str = "did:plc:bbbbbbbbbbbbbbbbbbbbbbbb";
const C: &str = "did:plc:cccccccccccccccccccccccc";

#[test]
fn public_ticket_requires_the_invited_repository_and_only_binds_one_key() {
    let (folder, sender) = profile();
    let (_b, b) = profile();
    let (_c, c) = profile();
    sender.community_found().unwrap();
    let reservation = sender.reserve_bluesky(A, B, "b.test").unwrap();
    let ticket = &reservation.ticket;
    assert_eq!(
        sender.reserve_bluesky(A, B, "renamed.test").unwrap(),
        reservation
    );
    assert_eq!(sender.community_status().unwrap().available, 1);
    let claim = ticket.claim(b.identity()).unwrap();
    assert!(sender.bind_bluesky(ticket, B, &claim).is_err());
    sender.mark_bluesky_published(ticket, false).unwrap();
    let mut forged = ticket.clone();
    forged.recipient = C.into();
    assert!(forged.verify().is_err());
    assert!(sender.bind_bluesky(ticket, C, &claim).is_err());
    let mut stolen = claim.clone();
    stolen.author = c.identity().membership_key();
    assert!(sender.bind_bluesky(ticket, B, &stolen).is_err());
    let grant = sender.bind_bluesky(ticket, B, &claim).unwrap();
    drop(sender);
    let sender = Store::open(folder.path()).unwrap();
    assert_eq!(sender.bind_bluesky(ticket, B, &claim).unwrap(), grant);
    assert!(
        sender
            .bind_bluesky(ticket, B, &ticket.claim(c.identity()).unwrap())
            .is_err()
    );
    assert!(c.accept_bluesky(ticket, B, &grant).is_err());
    assert!(b.accept_bluesky(ticket, C, &grant).is_err());
    sender.mark_bluesky_published(ticket, true).unwrap();
    b.accept_bluesky(ticket, B, &grant).unwrap();
    assert_eq!(b.community_status().unwrap().available, 2);
    let graph = b.community_graph().unwrap().unwrap();
    assert!(!serde_json::to_string(&graph).unwrap().contains("did:"));
    sender.community_merge(graph).unwrap();
    assert_eq!(sender.community_status().unwrap().available, 1);
}
#[test]
fn offline_and_bluesky_slots_are_shared() {
    let (_a, a) = profile();
    let (_b, b) = profile();
    a.community_found().unwrap();
    a.community_invite(&b.identity().membership_key()).unwrap();
    let r = a.reserve_bluesky(A, B, "b.test").unwrap();
    assert_eq!(r.ticket.slot, 1);
    assert!(a.reserve_bluesky(A, C, "c.test").is_err());
    assert!(
        a.community_invite(&mdt_core::Identity::generate().membership_key())
            .is_err()
    );
}
#[test]
fn published_proof_omits_unrelated_members() {
    let (_a, a) = profile();
    let (_b, b) = profile();
    let (_c, c) = profile();
    let (_d, d) = profile();
    a.community_found().unwrap();
    let root = a.identity().membership_key();
    for guest in [&b, &c] {
        let invite = a
            .community_invite(&guest.identity().membership_key())
            .unwrap();
        guest.community_accept(&invite, &root).unwrap();
        a.community_merge(guest.community_graph().unwrap().unwrap())
            .unwrap();
    }
    b.community_merge(a.community_graph().unwrap().unwrap())
        .unwrap();
    let ticket = b.reserve_bluesky(B, C, "guest.test").unwrap().ticket;
    b.mark_bluesky_published(&ticket, false).unwrap();
    let grant = b
        .bind_bluesky(&ticket, C, &ticket.claim(d.identity()).unwrap())
        .unwrap();
    assert!(!grant.contains(&c.identity().membership_key()));
    d.accept_bluesky(&ticket, C, &grant).unwrap();
    assert_eq!(d.community_status().unwrap().members.len(), 3);
}
