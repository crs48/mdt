use anyhow::Result;
use mdt_core::{
    Reaction, Store,
    interests::{Action, Group, Interest},
    portable,
    public_profile::ProfileDraft,
};
use serde_json::{Value, json};
use std::{fs, slice};
use tempfile::tempdir;

const PRIVATE: &str = ".mdt/private/interests";

fn cites(topics: &[Interest], id: &str, kind: &str) -> bool {
    topics
        .iter()
        .any(|topic| topic.evidence.iter().any(|e| e.id == id && e.kind == kind))
}

fn declare(store: &Store, topic: &str) -> Result<String> {
    Ok(store
        .publish_profile(
            ProfileDraft {
                interests: vec![topic.into()],
                ..Default::default()
            },
            None,
        )?
        .id
        .unwrap())
}

#[test]
fn editable_files_keep_corrections_across_restarts_and_index_rebuilds() -> Result<()> {
    let dir = tempdir()?;
    let store = Store::open(dir.path())?;
    let post = store.publish("#gardening".into(), None)?;
    let first = store.private_interests(&[], None)?;
    assert!(cites(&first.expressed, &post.id, "post"));
    assert!(first.engaged.is_empty());
    assert!(first.expressed[0].recent > 0);
    assert_eq!(first.expressed[0].previous, 0);
    assert_eq!(store.interest_post(&post.id)?, post);

    let private = dir.path().join(PRIVATE);
    let expressed = private.join("expressed.json");
    let mut doc: Value = serde_json::from_slice(&fs::read(&expressed)?)?;
    let topic = &mut doc["topics"][0];
    assert_eq!(topic["evidence"][0]["id"], post.id);
    let key = topic["key"].as_str().unwrap().to_owned();
    let original = topic["label"].as_str().unwrap().to_owned();
    topic["label"] = json!("Food forests");
    topic["hidden"] = json!(true);
    // Evidence is derived only from eligible signed records, even after a manual edit.
    topic["evidence"][0]["id"] = json!("f".repeat(64));
    fs::write(&expressed, serde_json::to_vec_pretty(&doc)?)?;

    // Deleting the learned index must not erase manual corrections.
    let index = private.join("vectors.json");
    fs::remove_file(&index)?;
    drop(store);
    let store = Store::open(dir.path())?;
    store.rebuild_index()?;
    let rebuilt = store.private_interests(&[], Some(Action::Rebuild))?;
    assert!(index.is_file());
    let edited = rebuilt.expressed.iter().find(|t| t.key == key).unwrap();
    assert_eq!(edited.evidence[0].id, post.id);
    assert_eq!(edited.label, "Food forests");
    assert_eq!(edited.original, original);
    assert!(edited.hidden);

    let reset = store.private_interests(
        &[],
        Some(Action::Edit {
            group: Group::Expressed,
            key: key.clone(),
            label: None,
            hidden: false,
        }),
    )?;
    let item = reset.expressed.iter().find(|t| t.key == key).unwrap();
    assert_eq!(item.label, original);
    assert!(!item.hidden);
    assert_eq!(store.public_page(0)?.posts, vec![post]);
    Ok(())
}

#[test]
fn local_bookmark_edits_survive_removal_but_never_publish_or_export() -> Result<()> {
    let a = tempdir()?;
    let b = tempdir()?;
    let store = Store::open(a.path())?;
    let other = Store::open(b.path())?;
    let post = other.publish("#embodiment".into(), None)?;
    store.receive_public(&post)?;
    let ids = slice::from_ref(&post.id);
    let first = store.private_interests(ids, None)?;
    assert!(first.expressed.is_empty());
    assert!(cites(&first.engaged, &post.id, "bookmark"));
    let key = first.engaged[0].key.clone();
    let private_label = "Private movement practice";
    store.private_interests(
        ids,
        Some(Action::Edit {
            group: Group::Engaged,
            key: key.clone(),
            label: Some(private_label.into()),
            hidden: true,
        }),
    )?;
    let disk: Value =
        serde_json::from_slice(&fs::read(a.path().join(PRIVATE).join("engaged.json"))?)?;
    assert!(
        disk["topics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["label"] == private_label
                && t["hidden"] == true
                && t["evidence"][0]["id"] == post.id)
    );
    assert!(store.private_interests(&[], None)?.engaged.is_empty());
    let restored = store.private_interests(ids, None)?;
    let edited = restored.engaged.iter().find(|t| t.key == key).unwrap();
    assert!(edited.hidden);
    assert_eq!(edited.label, private_label);

    let id = declare(&store, "Maps")?;
    let signed = store.get(&id)?.unwrap();
    signed.verify()?;
    let bundle = a.path().join("profile.mdt.zip");
    store.export(&id, &bundle)?;
    assert_eq!(portable::load(&bundle)?.post, signed);
    for secret in [private_label, "embodiment", &post.id] {
        assert!(!signed.body.to_lowercase().contains(&secret.to_lowercase()));
    }
    let public = store.public_author_page(&store.identity().public_key(), 0)?;
    assert_eq!(public.posts, vec![signed.clone()]);
    other.receive_public(&signed)?;
    let profile = other.profile_summary(&store.identity().public_key())?;
    assert_eq!(profile.interests, ["Maps"]);
    assert_eq!(store.private_interests(ids, None)?.declared, ["Maps"]);
    Ok(())
}

#[test]
fn reading_requires_consent_and_can_be_forgotten() -> Result<()> {
    let a = tempdir()?;
    let b = tempdir()?;
    let store = Store::open(a.path())?;
    let other = Store::open(b.path())?;
    let post = other.publish("#gardening".into(), None)?;
    store.receive_public(&post)?;
    assert!(!store.record_interest_read(&post.id)?);
    let before = store.private_interests(&[], None)?;
    assert!(!before.tracking);
    assert!(!store.interest_read_enabled()?);
    assert_eq!(before.read_count, 0);
    assert!(before.engaged.is_empty());

    store.private_interests(&[], Some(Action::TrackReads { enabled: true }))?;
    assert!(store.record_interest_read(&post.id)?);
    store.record_interest_read(&post.id)?;
    let after = store.private_interests(&[], None)?;
    assert!(after.tracking);
    assert_eq!(after.read_count, 1);
    assert!(store.interest_read_enabled()?);
    assert!(cites(&after.engaged, &post.id, "read"));
    let cleared = store.private_interests(&[], Some(Action::ClearReads))?;
    assert_eq!(cleared.read_count, 0);
    assert!(cleared.engaged.is_empty());
    for filename in ["reads.json", "engaged.json"] {
        let json = fs::read_to_string(a.path().join(PRIVATE).join(filename))?;
        assert!(!json.contains(&post.id));
    }
    assert!(store.record_interest_read(&post.id)?);
    let disabled = store.private_interests(&[], Some(Action::TrackReads { enabled: false }))?;
    assert!(!disabled.tracking);
    assert!(!store.interest_read_enabled()?);
    assert_eq!(disabled.read_count, 0);
    assert!(disabled.engaged.is_empty());
    assert!(!store.record_interest_read(&post.id)?);
    assert!(
        store
            .public_author_page(&store.identity().public_key(), 0)?
            .posts
            .is_empty()
    );
    Ok(())
}

#[test]
fn reversed_actions_and_unavailable_sources_stop_contributing() -> Result<()> {
    let a = tempdir()?;
    let b = tempdir()?;
    let store = Store::open(a.path())?;
    let other = Store::open(b.path())?;
    let post = other.publish("#gardening".into(), None)?;
    store.receive_public(&post)?;
    let report = || store.private_interests(&[], None);
    store.set_reaction(&post.id, Reaction::Like, true)?;
    assert!(cites(&report()?.engaged, &post.id, "like"));
    store.set_reaction(&post.id, Reaction::Like, false)?;
    assert!(report()?.engaged.is_empty());

    let reply = store.publish("#somatics".into(), Some(post.id.clone()))?;
    let both = report()?;
    assert!(cites(&both.expressed, &reply.id, "reply"));
    assert!(cites(&both.engaged, &post.id, "replied_to"));
    store.withdraw(&reply.id, String::new())?;
    let removed = report()?;
    assert!(removed.engaged.is_empty());
    assert!(!cites(&removed.expressed, &reply.id, "reply"));
    assert!(store.interest_post(&reply.id).is_err());

    let bookmarks = slice::from_ref(&post.id);
    store.receive_public(&other.withdraw(&post.id, String::new())?.0)?;
    assert!(store.private_interests(bookmarks, None)?.engaged.is_empty());
    assert!(store.interest_post(&post.id).is_err());
    Ok(())
}

#[test]
fn related_labels_and_recommended_posts_are_local_and_respect_blocks() -> Result<()> {
    let a = tempdir()?;
    let b = tempdir()?;
    let store = Store::open(a.path())?;
    let other = Store::open(b.path())?;
    declare(&store, "Somatics")?;
    let author = other.identity().public_key();
    let profile = declare(&other, "Embodiment")?;
    store.receive_public(&other.get(&profile)?.unwrap())?;
    let post = other.publish("#embodiment".into(), None)?;
    store.receive_public(&post)?;
    let before = store.public_page(0)?.posts;
    let compare = store.interest_comparison(&author, &[])?;
    assert!(
        compare
            .related
            .iter()
            .any(|r| r.mine == "Somatics" && r.theirs == "Embodiment")
    );
    let recommendation = compare
        .recommendations
        .iter()
        .find(|r| r.post.id == post.id)
        .unwrap();
    assert!(recommendation.interests.iter().any(|t| t == "Somatics"));
    assert_eq!(store.public_page(0)?.posts, before);
    store.block(&author)?;
    let blocked = store.interest_comparison(&author, &[])?;
    assert!(blocked.recommendations.is_empty());
    assert!(blocked.related.is_empty());
    assert!(store.interest_post(&post.id).is_err());
    Ok(())
}

#[test]
fn private_signals_can_recommend_without_a_profile_and_hiding_them_opts_out() -> Result<()> {
    let a = tempdir()?;
    let b = tempdir()?;
    let store = Store::open(a.path())?;
    let other = Store::open(b.path())?;
    let author = other.identity().public_key();
    let saved = other.publish("#gardening".into(), None)?;
    let candidate = other.publish("#gardening with native flowers".into(), None)?;
    store.receive_public(&saved)?;
    store.receive_public(&candidate)?;
    assert!(
        store
            .interest_comparison(&author, &[])?
            .recommendations
            .is_empty()
    );
    let ids = slice::from_ref(&saved.id);
    let compare = store.interest_comparison(&author, ids)?;
    assert!(
        compare
            .recommendations
            .iter()
            .any(|r| r.post.id == candidate.id)
    );
    for topic in store.private_interests(ids, None)?.engaged {
        store.private_interests(
            ids,
            Some(Action::Edit {
                group: Group::Engaged,
                key: topic.key,
                label: None,
                hidden: true,
            }),
        )?;
    }
    assert!(
        store
            .interest_comparison(&author, ids)?
            .recommendations
            .is_empty()
    );
    assert!(
        store
            .public_author_page(&store.identity().public_key(), 0)?
            .posts
            .is_empty()
    );
    Ok(())
}

#[test]
fn disposable_model_and_user_edits_have_distinct_recovery_paths() -> Result<()> {
    let dir = tempdir()?;
    let store = Store::open(dir.path())?;
    let post = store.publish("#somatics".into(), None)?;
    store.private_interests(&[], None)?;
    let private = dir.path().join(PRIVATE);
    let vectors = private.join("vectors.json");
    fs::write(&vectors, b"incomplete")?;
    let recovered = store.private_interests(&[], None)?;
    assert!(cites(&recovered.expressed, &post.id, "post"));
    serde_json::from_slice::<Value>(&fs::read(vectors)?)?;

    // An unfinished user edit must not be overwritten with freshly inferred data.
    let edits = private.join("expressed.json");
    let unfinished = br#"{"topics":[{"label":"A work in progress"#;
    fs::write(&edits, unfinished)?;
    assert!(store.private_interests(&[], Some(Action::Rebuild)).is_err());
    assert_eq!(fs::read(edits)?, unfinished);
    Ok(())
}

#[test]
fn feed_picks_filter_public_candidates_by_visible_local_interests() -> Result<()> {
    let a = tempdir()?;
    let b = tempdir()?;
    let store = Store::open(a.path())?;
    let other = Store::open(b.path())?;
    declare(&store, "Somatics")?;
    store.publish("#gardening".into(), None)?;
    let saved = other.publish("#photography".into(), None)?;
    let garden = other.publish("#gardening".into(), None)?;
    let related = other.publish("#embodiment".into(), None)?;
    let unrelated = other.publish("#jazz".into(), None)?;
    let circle = other.publish(
        "<!-- mdt.audience {\"id\":\"0123456789abcdef\"} -->\n\n#gardening".into(),
        None,
    )?;
    let private = other.publish("Private #gardening".into(), None)?;
    store.import_document(&private.to_markdown()?)?;
    for post in [&saved, &garden, &related, &unrelated, &circle] {
        store.receive_public(post)?;
    }
    let bookmarks = slice::from_ref(&saved.id);
    let ids = [
        garden.id.clone(),
        related.id.clone(),
        unrelated.id,
        circle.id,
        private.id,
    ];
    let picks = store.interest_picks(&ids, bookmarks, None)?;
    for label in ["Somatics", "Gardening", "Photography"] {
        assert!(picks.topics.iter().any(|t| t == label), "{label}");
    }
    assert_eq!(picks.recommendations.len(), 2);
    assert!(
        picks
            .recommendations
            .iter()
            .any(|r| r.post.id == related.id)
    );
    let filtered = store.interest_picks(&ids, bookmarks, Some("Gardening"))?;
    assert_eq!(filtered.recommendations.len(), 1);
    assert_eq!(filtered.recommendations[0].post, garden);
    assert_eq!(filtered.recommendations[0].interests, ["Gardening"]);

    // A stale or invented filter cannot turn picks into an unrestricted search.
    assert!(
        store
            .interest_picks(&ids, bookmarks, Some("Jazz"))?
            .recommendations
            .is_empty()
    );
    let topic = store
        .private_interests(bookmarks, None)?
        .expressed
        .remove(0);
    store.private_interests(
        bookmarks,
        Some(Action::Edit {
            group: Group::Expressed,
            key: topic.key,
            label: None,
            hidden: true,
        }),
    )?;
    let hidden = store.interest_picks(&ids, bookmarks, Some("Gardening"))?;
    assert!(!hidden.topics.iter().any(|t| t == "Gardening"));
    assert!(hidden.recommendations.is_empty());
    store.receive_public(&other.withdraw(&related.id, String::new())?.0)?;
    assert!(
        store
            .interest_picks(&ids, bookmarks, None)?
            .recommendations
            .is_empty()
    );
    Ok(())
}
