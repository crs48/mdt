use anyhow::Result;
use mdt_core::{
    Document, Reaction, Source, Store,
    public_profile::{Feature, ProfileDraft, ProfileTheme},
};
use std::collections::HashSet;
use tempfile::tempdir;

fn feature(id: &str, caption: &str) -> Feature {
    Feature {
        id: id.into(),
        caption: caption.into(),
    }
}

#[test]
fn profile_and_ordered_features_sync_out_of_order_and_survive_rebuild() -> Result<()> {
    let a = tempdir()?;
    let b = tempdir()?;
    let writer = Store::open(a.path())?;
    let reader = Store::open(b.path())?;
    let author = writer.identity().public_key();
    let first = writer.publish("A walk".into(), None)?;
    let second = writer.publish("A story".into(), None)?;
    writer.set_setting("name", "River")?;
    writer.set_setting("draft", "Not yet ready")?;
    writer.follow(&reader.identity().public_key(), "Private nickname", true)?;
    let draft = || ProfileDraft {
        bio: "Books -->\n[More](mdt://post/)".into(),
        url: "https://example.org/path?key=1&other=2".into(),
        now: "Walking 🌱".into(),
        interests: vec!["Books".into(), "Hiking".into()],
        theme: ProfileTheme::Meadow,
        featured: vec![
            feature(&second.id, "Why I write"),
            feature(&first.id, "Where I walk"),
        ],
        following: None,
    };
    let id = writer.publish_profile(draft(), None)?.id.unwrap();
    assert_eq!(writer.setting("draft")?.unwrap(), "Not yet ready");
    assert_eq!(writer.site_posts()?.len(), 2);
    let signed = writer.get(&id)?.unwrap();
    signed.verify()?;
    assert!(!signed.body.contains("Private nickname"));
    assert!(!signed.body.contains(&reader.identity().public_key()));
    assert_eq!(signed.body.matches("-->").count(), 1);
    assert_eq!(
        writer.publish_profile(draft(), Some(&id))?.id.as_ref(),
        Some(&id)
    );
    assert!(writer.publish_profile(draft(), None).is_err());
    writer.set_setting("name", "River S.")?;
    let next = writer.publish_profile(draft(), Some(&id))?.id.unwrap();
    let revised = writer.get(&next)?.unwrap();
    assert_eq!(revised.root_id(), id);
    assert!(
        writer
            .publish_profile(ProfileDraft::default(), Some(&id))
            .is_err()
    );
    // The signed edit is not authoritative until its ancestry arrives.
    reader.receive_public(&revised)?;
    assert!(reader.public_profile(&author, None)?.id.is_none());
    reader.receive_public(&signed)?;
    let partial = reader.public_profile(&author, None)?;
    assert_eq!(partial.id.unwrap(), next);
    assert!(partial.featured.iter().all(|f| f.post.is_none()));
    reader.receive_public(&second)?;
    reader.receive_public(&first)?;
    let edit = writer.revise(
        vec![first.id.clone()],
        "An evening walk".into(),
        vec![],
        None,
    )?;
    reader.receive_public(&edit)?;
    reader.rebuild_index()?;
    let page = reader.public_profile(&author, None)?;
    let summary = reader.profile_summary(&author)?;
    assert_eq!(summary.interests, page.interests);
    assert!(summary.posts.is_empty() && summary.next.is_none());
    assert!(summary.featured.iter().all(|f| f.post.is_none()));
    let json = serde_json::to_value(&page)?;
    assert_eq!(json["theme"], "meadow");
    assert_eq!(json["name"], "River S.");
    assert_eq!(json["bio"], draft().bio);
    assert_eq!(json["featured"][0]["id"], second.id);
    assert_eq!(json["featured"][0]["caption"], "Why I write");
    assert_eq!(json["featured"][1]["post"]["id"], edit.id);
    assert!(json["following"].is_null());
    assert_eq!(page.posts.len(), 2);
    reader.receive_public(&writer.withdraw(&first.id, String::new())?.0)?;
    let page = reader.public_profile(&author, None)?;
    assert!(page.featured[1].post.is_none());
    assert_eq!(page.posts.len(), 1);
    reader.receive_public(&writer.withdraw(&next, String::new())?.0)?;
    let withdrawn = reader.public_profile(&author, None)?;
    assert!(withdrawn.id.is_none() && withdrawn.featured.is_empty());
    reader.block(&author)?;
    assert!(reader.public_profile(&author, None)?.posts.is_empty());
    Ok(())
}

#[test]
fn selections_cannot_publish_private_or_unrelated_posts() -> Result<()> {
    let a = tempdir()?;
    let b = tempdir()?;
    let writer = Store::open(a.path())?;
    let peer = Store::open(b.path())?;
    let author = writer.identity().public_key();
    let foreign = peer.publish("Another person".into(), None)?;
    writer.receive_public(&foreign)?;
    let private = writer
        .import_source(
            "Unshared".into(),
            Source {
                platform: "x".into(),
                account: "somebody".into(),
                post_id: "42".into(),
                url: "https://example.org/42".into(),
                created_at: String::new(),
            },
        )?
        .unwrap();
    let circle = writer.publish(
        "<!-- mdt.audience {\"id\":\"0123456789abcdef\"} -->\n\nFor my circle".into(),
        None,
    )?;
    let altered = Document::create_revision(
        writer.identity(),
        "Writer",
        "Missing directive".into(),
        &circle,
        vec![circle.id.clone()],
        vec![],
    )?;
    writer.receive_public(&altered)?;
    let reply = writer.publish("Reply".into(), Some(foreign.id.clone()))?;
    let repost = writer
        .set_reaction(&foreign.id, Reaction::Repost, true)?
        .remove(0);
    let removed = writer.publish("Removed".into(), None)?;
    writer.withdraw(&removed.id, String::new())?;
    for excluded in [
        &foreign, &private, &circle, &altered, &reply, &repost, &removed,
    ] {
        let draft = ProfileDraft {
            featured: vec![feature(&excluded.id, "")],
            ..Default::default()
        };
        assert!(
            writer.publish_profile(draft, None).is_err(),
            "{}",
            excluded.body
        );
    }
    assert!(writer.public_profile(&author, None)?.posts.is_empty());
    let original = writer.publish("Current".into(), None)?;
    writer.revise_locally(vec![original.id.clone()], "Not public".into(), vec![])?;
    let valid = ProfileDraft {
        featured: vec![feature(&original.id, "")],
        ..Default::default()
    };
    let profile = writer.publish_profile(valid, None)?;
    assert_eq!(profile.posts, vec![original.clone()]);
    assert_eq!(profile.featured[0].post.as_ref(), Some(&original));
    // A copied profile signed by a different account cannot expose the original selections.
    let copied = peer.publish(writer.get(&profile.id.unwrap())?.unwrap().body, None)?;
    writer.receive_public(&copied)?;
    assert!(
        writer
            .public_profile(&copied.metadata.author, None)?
            .featured[0]
            .post
            .is_none()
    );
    Ok(())
}

#[test]
fn validate_before_signing_and_check_the_exact_disclosure() -> Result<()> {
    let a = tempdir()?;
    let store = Store::open(a.path())?;
    let key = "a".repeat(64);
    store.follow(&key, "Local name", true)?;
    for draft in [
        ProfileDraft {
            bio: "x".repeat(321),
            ..Default::default()
        },
        ProfileDraft {
            now: "a\nb".into(),
            ..Default::default()
        },
        ProfileDraft {
            url: "javascript:alert(1)".into(),
            ..Default::default()
        },
        ProfileDraft {
            url: "https://user:password@example.org".into(),
            ..Default::default()
        },
        ProfileDraft {
            interests: vec!["Tea".into(), " tea ".into()],
            ..Default::default()
        },
        ProfileDraft {
            following: Some(vec![]),
            ..Default::default()
        },
        ProfileDraft {
            following: Some(vec![key.clone(), key.clone()]),
            ..Default::default()
        },
        ProfileDraft {
            following: Some(vec!["b".repeat(64)]),
            ..Default::default()
        },
    ] {
        assert!(store.publish_profile(draft, None).is_err());
    }
    assert!(store.public_page(0)?.posts.is_empty());
    let profile = store.publish_profile(
        ProfileDraft {
            following: Some(vec![key]),
            ..Default::default()
        },
        None,
    )?;
    let post = store.get(&profile.id.unwrap())?.unwrap();
    store.revise(
        vec![post.id],
        format!("{}\nNew text", post.body),
        vec![],
        None,
    )?;
    let page = store.public_profile(&store.identity().public_key(), None)?;
    assert!(page.following.is_none());
    Ok(())
}

#[test]
fn cursor_reaches_older_posts_and_features_do_not_depend_on_the_current_page() -> Result<()> {
    let a = tempdir()?;
    let store = Store::open(a.path())?;
    let author = store.identity().public_key();
    for n in 0..22 {
        store.publish(format!("Post {n}"), None)?;
    }
    let first = store.public_profile(&author, None)?;
    assert_eq!(first.posts.len(), 20);
    let second = store.public_profile(&author, first.next)?;
    assert_eq!(second.posts.len(), 2);
    assert!(second.next.is_none());
    assert!(second.posts.iter().all(|post| !first.posts.contains(post)));
    let id = &second.posts[1].id;
    let page = store.publish_profile(
        ProfileDraft {
            featured: vec![feature(id, "")],
            ..Default::default()
        },
        None,
    )?;
    assert_eq!(page.posts, first.posts);
    assert_eq!(&page.featured[0].post.as_ref().unwrap().id, id);
    Ok(())
}

#[test]
fn branches_resolve_to_one_public_head_and_never_duplicate_profile_records() -> Result<()> {
    let a = tempdir()?;
    let store = Store::open(a.path())?;
    let me = store.identity().public_key();
    let original = store.publish("Original".into(), None)?;
    let branch =
        |id: &str, text: &str| store.revise(vec![id.to_owned()], text.into(), vec![], None);
    let a = branch(&original.id, "Edit A")?;
    let b = branch(&original.id, "Edit B")?;
    let visible = [a, b]
        .into_iter()
        .max_by_key(|d| (d.metadata.created_at, d.id.clone()))
        .unwrap();
    let profile = store.publish_profile(
        ProfileDraft {
            featured: vec![feature(&original.id, "")],
            ..Default::default()
        },
        None,
    )?;
    assert_eq!(profile.featured[0].post.as_ref(), Some(&visible));
    assert_eq!(profile.posts, vec![visible.clone()]);
    let root = profile.id.unwrap();
    let updated = store.publish_profile(ProfileDraft::default(), Some(&root))?;
    branch(&root, "A generic editor removed the hint")?;
    let profile = store.public_profile(&me, None)?;
    assert_eq!(profile.id, updated.id);
    assert_eq!(profile.posts, vec![visible]);
    Ok(())
}

#[test]
fn large_posts_use_byte_bounded_pages_and_only_load_features_once() -> Result<()> {
    let a = tempdir()?;
    let store = Store::open(a.path())?;
    let author = store.identity().public_key();
    let mut ids = HashSet::new();
    for i in 0..11 {
        ids.insert(
            store
                .publish(format!("{i} {}", "x".repeat(230_000)), None)?
                .id,
        );
    }
    let id = ids.iter().next().unwrap();
    let first = store.publish_profile(
        ProfileDraft {
            featured: vec![feature(id, "")],
            ..Default::default()
        },
        None,
    )?;
    assert!(first.featured[0].post.is_some());
    assert!(serde_json::to_vec(&first.posts)?.len() <= 2 * 1024 * 1024);
    let next = store.public_profile(&author, first.next)?;
    assert!(next.featured[0].post.is_none());
    assert!(next.next.is_none());
    for post in first.posts.into_iter().chain(next.posts) {
        assert!(ids.remove(&post.id));
    }
    assert!(ids.is_empty());
    Ok(())
}
