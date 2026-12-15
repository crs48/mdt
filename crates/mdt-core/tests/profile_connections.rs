use anyhow::Result;
use mdt_core::{Document, Store, public_profile::ProfileDraft};
use tempfile::tempdir;

fn publish(
    person: &Store,
    previous: Option<&str>,
    following: Option<Vec<String>>,
) -> Result<Document> {
    let profile = person.publish_profile(
        ProfileDraft {
            bio: "Playing mandolin".into(),
            following,
            ..Default::default()
        },
        previous,
    )?;
    Ok(person.get(&profile.id.unwrap())?.unwrap())
}

#[test]
fn following_is_live_for_self_and_shared_only_by_snapshot_for_others() -> Result<()> {
    let a = tempdir()?;
    let b = tempdir()?;
    let alice = Store::open(a.path())?;
    let bob = Store::open(b.path())?;
    let me = alice.identity().public_key();
    let friend = bob.identity().public_key();
    let c = tempdir()?;
    let carol = Store::open(c.path())?;
    let third = carol.identity().public_key();
    let blocked = "d".repeat(64);
    alice.set_setting("name", "Alice")?;
    bob.set_setting("name", "Bob")?;
    alice.follow(&me, "Self", true)?;
    alice.follow(&blocked, "Hidden", true)?;
    alice.block(&blocked)?;
    alice.follow(&third, "Local alias", true)?;
    alice.follow(&friend, "Another local alias", true)?;
    bob.follow(&me, "Viewer", true)?;
    bob.follow(&third, "Bob's contact name", true)?;
    bob.follow(&blocked, "Person blocked on Alice's side", true)?;

    // Neither a private import nor a circle-only name should surface as
    // the public label on someone else's shared subscription list.
    carol.set_setting("name", "Circle-only name")?;
    let circle = mdt_core::circles::Audience {
        id: "AAAAAAAAAAAAAAAA".into(),
    };
    alice.receive_public(&carol.publish(circle.attach("Private gathering")?, None)?)?;
    let import = carol.publish("Imported".into(), None)?;
    alice.import_document(&import.to_markdown()?)?;

    let private = publish(&bob, None, None)?;
    alice.receive_public(&private)?;
    let other = alice.profile_connections(&friend)?;
    assert!(other.following.is_none());
    assert!(other.followers.is_empty());
    assert!(other.mutuals.is_none());
    assert_eq!(other.follows_you, None);
    let mine = alice.profile_connections(&me)?;
    assert_eq!(mine.following.unwrap().len(), 2);
    assert!(mine.followers.is_empty());

    let shared = publish(
        &bob,
        Some(&private.id),
        Some(vec![third.clone(), me.clone(), blocked.clone()]),
    )?;
    alice.receive_public(&shared)?;
    let other = alice.profile_connections(&friend)?;
    assert_eq!(other.following.unwrap().len(), 2);
    assert_eq!(other.follows_you, Some(true));
    let common = other.mutuals.unwrap();
    assert_eq!(common.len(), 1);
    assert_eq!(common[0].author, third);
    assert_eq!(common[0].name, "");
    assert!(other.followers.is_empty()); // Alice's follow is private.
    let mine = alice.profile_connections(&me)?;
    assert_eq!(mine.followers.len(), 1);
    assert_eq!(mine.followers[0].name, "Bob");
    assert_eq!(mine.mutuals.unwrap()[0].author, friend);
    assert_eq!(mine.follows_you, None);

    let profile = publish(&alice, None, Some(vec![third.clone(), friend.clone()]))?;
    assert!(!profile.body.contains("Local alias"));
    bob.receive_public(&profile)?;
    assert_eq!(bob.profile_connections(&friend)?.followers[0].author, me);
    alice.follow(&friend, "", false)?;
    assert!(alice.profile_connections(&me)?.mutuals.unwrap().is_empty());
    assert_eq!(alice.profile_connections(&friend)?.followers[0].author, me);
    let hidden = publish(&alice, Some(&profile.id), None)?;
    bob.receive_public(&hidden)?;
    assert!(bob.profile_connections(&friend)?.followers.is_empty());
    assert!(bob.profile_connections(&me)?.following.is_none());

    alice.block(&friend)?;
    assert!(alice.profile_connections(&me)?.followers.is_empty());
    assert!(alice.profile_connections(&friend).is_err());
    assert!(alice.profile_connections("invalid").is_err());
    Ok(())
}

#[test]
fn explicit_empty_list_differs_from_unknown_and_withdrawn() -> Result<()> {
    let a = tempdir()?;
    let b = tempdir()?;
    let reader = Store::open(a.path())?;
    let writer = Store::open(b.path())?;
    let me = reader.identity().public_key();
    let them = writer.identity().public_key();
    let empty = publish(&writer, None, Some(vec![]))?;
    reader.receive_public(&empty)?;
    let view = reader.profile_connections(&them)?;
    assert!(view.following.unwrap().is_empty());
    assert!(view.mutuals.unwrap().is_empty());
    assert_eq!(view.follows_you, Some(false));
    writer.follow(&me, "Reader", true)?;
    let shared = publish(&writer, Some(&empty.id), Some(vec![me.clone()]))?;
    reader.receive_public(&shared)?;
    assert_eq!(reader.profile_connections(&me)?.followers.len(), 1);
    reader.receive_public(&writer.withdraw(&shared.id, String::new())?.0)?;
    assert!(reader.profile_connections(&me)?.followers.is_empty());
    assert!(reader.profile_connections(&them)?.following.is_none());
    Ok(())
}
