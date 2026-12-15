use mdt_core::Store;
use tempfile::tempdir;
#[test]
fn scoped_tags_and_private_invites() {
    let a = tempdir().unwrap();
    let b = tempdir().unwrap();
    let alice = Store::open(a.path()).unwrap();
    let bob = Store::open(b.path()).unwrap();
    let tag = "studio.example/o/sound";
    let token = alice
        .tag_invite("studio.example", "sound", &bob.identity().public_key())
        .unwrap();
    assert!(alice.verify_tag_invite(&token).is_err());
    assert!(
        bob.verify_tag_invite(&token.replace("sound", "video"))
            .is_err()
    );
    let p = alice.publish(format!("hello #{tag}."), None).unwrap();
    bob.receive_public(&p).unwrap();
    bob.publish("reply".into(), Some(p.id.clone())).unwrap();
    bob.publish(format!("#{tag}scape"), None).unwrap();
    assert_eq!(
        bob.directory().unwrap().people[0].0,
        alice.identity().public_key()
    );
    assert_eq!(
        bob.filtered_feed(None, false, None, Some(tag))
            .unwrap()
            .posts
            .len(),
        1
    );
    assert!(bob.tag_activity(&[]).unwrap().is_empty());
    assert_eq!(bob.tag_activity(&[token]).unwrap()[0].id, p.id);
}
