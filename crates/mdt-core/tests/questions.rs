use mdt_core::{
    Document, Identity, Store,
    questions::{Interaction, OptionLabel, Prompt, QuestionPage, Selection},
};
use serde_json::{Value, json};
use tempfile::tempdir;

const POLL: &str = "Interests?\n\n- Art\n- Books";
const TEXT: &str = "How was your day?";
const VOTE: &str = "Art";
const WRITTEN: &str = "Very nice.";

fn poll(mode: &str) -> Interaction {
    Interaction::Question(Prompt {
        prompt: (if mode == "text" { TEXT } else { "Interests?" }).into(),
        scope: "independent".into(),
        reuse_of: None,
        v: 1,
        mode: mode.into(),
        options: if mode == "text" {
            Vec::new()
        } else {
            [("a", "Art"), ("b", "Books")]
                .into_iter()
                .map(|(id, label)| OptionLabel {
                    id: id.into(),
                    label: label.into(),
                })
                .collect()
        },
    })
}
fn vote(ids: &[&str]) -> Interaction {
    Interaction::Answer(Selection {
        v: 1,
        profile: true,
        choice_ids: Some(ids.iter().map(|id| (*id).to_owned()).collect()),
    })
}
fn written_answer() -> Interaction {
    Interaction::Answer(Selection {
        v: 1,
        profile: false,
        choice_ids: None,
    })
}

#[test]
fn exact_questions_and_one_public_answer_per_key() {
    let a = tempdir().unwrap();
    let b = tempdir().unwrap();
    let alice = Store::open(a.path()).unwrap();
    let bob = Store::open(b.path()).unwrap();
    let q = alice
        .publish_question_post(POLL.into(), None, poll("single"), "question")
        .unwrap();
    let publish =
        |key| alice.publish_question_post(VOTE.into(), Some(q.id.clone()), vote(&["a"]), key);
    let own = publish("answer").unwrap();
    assert_eq!(own.id, publish("answer").unwrap().id);
    assert!(publish("duplicate").is_err());
    alice.withdraw(&own.id, String::new()).unwrap();
    // Simulate delivery from disconnected replicas with the same signing key.
    let reply = || receive(&bob, bob.identity(), VOTE, vote(&["a"]), Some(&q));
    let first = reply();
    assert!(bob.questions().unwrap().is_empty());
    bob.receive_public(&q).unwrap();
    let count = |s: &Store| {
        s.questions()
            .unwrap()
            .into_iter()
            .find(|v| v.post.id == q.id)
            .unwrap()
            .answers
            .iter()
            .filter(|a| a.selection.is_some())
            .count()
    };
    bob.publish("why?".into(), Some(q.id.clone())).unwrap();
    bob.revise_locally(vec![first.id.clone()], "private".into(), vec![])
        .unwrap();
    assert_eq!(count(&bob), 1);
    let duplicate = reply();
    assert_eq!(count(&bob), 0);
    let notice = bob.withdraw(&duplicate.id, String::new()).unwrap().0;
    alice.receive_public(&notice).unwrap();
    alice.receive_public(&duplicate).unwrap();
    alice.receive_public(&first).unwrap();
    let revised = alice
        .revise_interactive(
            vec![q.id.clone()],
            POLL.replace("Interests?", "Choose one"),
            vec![],
            None,
            Some(poll("single")),
        )
        .unwrap();
    alice.rebuild_index().unwrap();
    assert_eq!(count(&alice), 1);
    assert!(
        alice
            .questions()
            .unwrap()
            .iter()
            .any(|v| v.post.id == revised.id && v.answers.is_empty())
    );
    let fork1 = bob
        .revise_interactive(
            vec![first.id.clone()],
            VOTE.into(),
            vec![],
            None,
            Some(vote(&["a"])),
        )
        .unwrap();
    let fork2 = bob
        .revise_interactive(
            vec![first.id],
            VOTE.into(),
            vec![],
            None,
            Some(vote(&["a"])),
        )
        .unwrap();
    assert_eq!(count(&bob), 0);
    bob.revise_interactive(
        vec![fork1.id, fork2.id],
        VOTE.into(),
        vec![],
        None,
        Some(vote(&["a"])),
    )
    .unwrap();
    assert_eq!(count(&bob), 1);
    alice.withdraw(&q.id, String::new()).unwrap();
    assert!(alice.questions().unwrap().is_empty());
}

#[test]
fn multiple_choice_checks_membership_and_keeps_one_ballot() {
    let dir = tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    let question = store
        .publish_question_post(POLL.into(), None, poll("multiple"), "ask")
        .unwrap();
    let submit = |ids: &[&str]| {
        store.publish_question_post(
            "My interests".into(),
            Some(question.id.clone()),
            vote(ids),
            "vote",
        )
    };
    for invalid in [vec![], vec!["a", "a"], vec!["missing"]] {
        assert!(submit(&invalid).is_err());
    }
    let post = submit(&["a", "b"]).unwrap();
    assert_eq!(submit(&["a", "b"]).unwrap().id, post.id);
    assert!(submit(&["b"]).is_err(), "idempotency binds metadata too");
    let results = store.questions().unwrap();
    assert_eq!(results[0].answers.len(), 1);
    assert_eq!(results[0].answers[0].post.id, post.id);
    assert!(results[0].answers[0].selection.is_some());
}

fn receive(
    store: &Store,
    who: &Identity,
    body: &str,
    interaction: Interaction,
    parent: Option<&Document>,
) -> Document {
    let doc = Document::create_interactive(
        who,
        "Peer",
        body.into(),
        parent.map(|p| p.id.clone()),
        interaction,
    )
    .unwrap();
    store.receive_public(&doc).unwrap();
    doc
}
fn page(store: &Store, query: Value) -> QuestionPage {
    store
        .question_page(serde_json::from_value(query).unwrap())
        .unwrap()
}

#[test]
fn public_threaded_prompts_badges_and_paginated_details() {
    let dir = tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    let parent = store
        .publish("What do you do at weekends?".into(), None)
        .unwrap();
    assert!(
        store
            .publish_question_post(
                POLL.into(),
                Some("a".repeat(64)),
                poll("multiple"),
                "missing"
            )
            .is_err()
    );
    let question = store
        .publish_question_post(POLL.into(), Some(parent.id.clone()), poll("multiple"), "q")
        .unwrap();
    assert_eq!(
        question.metadata.reply_to.as_deref(),
        Some(parent.id.as_str())
    );
    let comment = store
        .publish("Tell me more".into(), Some(question.id.clone()))
        .unwrap();
    let ids = vec![parent.id.clone(), question.id.clone(), comment.id];
    let badges = store.question_badges(&ids).unwrap();
    assert_eq!(badges.len(), 1);
    assert_eq!(badges[&question.id].title, "Interests?");
    assert!(!badges[&question.id].answered);
    let me = store
        .publish_question_post(VOTE.into(), Some(question.id.clone()), vote(&["a"]), "vote")
        .unwrap();
    let a = receive(
        &store,
        &Identity::generate(),
        VOTE,
        vote(&["a"]),
        Some(&question),
    );
    let b = receive(
        &store,
        &Identity::generate(),
        VOTE,
        vote(&["a"]),
        Some(&question),
    );
    let badges = store.question_badges(&ids).unwrap();
    assert!(badges[&question.id].answered);
    assert_eq!(badges[&question.id].total, 3);
    let browse = page(&store, json!({"scope":"all","search":"INTERESTS"}));
    assert_eq!(browse.total, 1);
    assert_eq!(browse.items[0].answers.len(), 1);
    assert_eq!(browse.items[0].answers[0].post.id, me.id);
    let wire = serde_json::to_value(&browse).unwrap();
    assert_eq!(wire["items"][0]["counts"], json!({"a":3,"b":0}));
    assert_eq!(wire["items"][0]["total"], 3);
    let detail = |after: Option<String>| {
        page(
            &store,
            json!({"scope":"detail","id":question.id,"after":after,"limit":1}),
        )
    };
    let first = detail(None);
    assert_eq!(first.total, 2);
    assert_eq!(first.items[0].answers.len(), 2);
    assert_eq!(first.items[0].answers[0].post.id, me.id);
    assert!(first.next.is_some());
    let second = detail(first.next);
    assert!(second.next.is_none());
    assert_eq!(second.items[0].answers.len(), 2);
    assert_eq!(second.items[0].answers[0].post.id, me.id);
    assert_ne!(
        first.items[0].answers[1].post.id,
        second.items[0].answers[1].post.id
    );
    store.block(&a.metadata.author).unwrap();
    assert_eq!(store.question_totals(&question.id).unwrap().total, 2);
    assert_eq!(detail(None).items[0].answers[1].post.id, b.id);
    store.withdraw(&question.id, String::new()).unwrap();
    assert!(store.question_totals(&question.id).is_err());
    assert!(store.question_badges(&ids).unwrap().is_empty());
    assert!(
        store
            .publish_question_post(TEXT.into(), Some(question.id), poll("text"), "gone")
            .is_err()
    );
}

#[test]
fn profiles_and_comparisons_page_across_the_complete_answer_sets() {
    let dir = tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    let peer = Identity::generate();
    let asked = || receive(&store, &peer, POLL, poll("multiple"), None);
    let same = asked();
    let different = asked();
    let mine = asked();
    let theirs = asked();
    let written = receive(&store, &peer, TEXT, poll("text"), None);
    let _neither = receive(&store, &peer, TEXT, poll("text"), None);
    let my_vote = |q: &Document, body: &str, interaction| {
        store
            .publish_question_post(body.into(), Some(q.id.clone()), interaction, &q.id)
            .unwrap()
    };
    my_vote(&same, "Both", vote(&["a", "b"]));
    my_vote(&different, "Both", vote(&["a", "b"]));
    my_vote(&mine, VOTE, vote(&["a"]));
    my_vote(&written, WRITTEN, written_answer());
    receive(&store, &peer, "Both", vote(&["b", "a"]), Some(&same));
    receive(&store, &peer, VOTE, vote(&["a"]), Some(&different));
    receive(&store, &peer, VOTE, vote(&["a"]), Some(&theirs));
    receive(&store, &peer, WRITTEN, written_answer(), Some(&written));
    let profile = |scope| page(&store, json!({"scope":scope,"person":peer.public_key()}));
    assert_eq!(profile("asked").total, 6);
    assert_eq!(profile("answered").total, 4);
    assert_eq!(profile("featured").total, 3);
    assert_eq!(page(&store, json!({"scope":"unanswered"})).total, 2);
    let compare = |filter, after: Option<String>| {
        page(
            &store,
            json!({"scope":"compare","person":peer.public_key(),"filter":filter,"limit":1,"after":after}),
        )
    };
    let all = compare("all", None);
    assert_eq!(all.total, 5);
    assert_eq!(all.items.len(), 1);
    assert!(all.next.is_some());
    assert_eq!(
        serde_json::to_value(all.comparison).unwrap(),
        json!({"same":1,"different":1,"written":1,"only_one":2})
    );
    for (filter, q) in [
        ("same", same),
        ("different", different),
        ("written", written),
    ] {
        let result = compare(filter, None);
        assert_eq!(result.items[0].post.id, q.id);
        assert_eq!(result.items[0].answers.len(), 2);
        assert_eq!(result.total, 1);
        assert!(result.next.is_none());
        assert_eq!(result.comparison.unwrap().only_one, 2);
    }
    let first = compare("only_one", None);
    assert_eq!(first.total, 2);
    assert!(first.next.is_some());
    let second = compare("only_one", first.next);
    assert_ne!(first.items[0].post.id, second.items[0].post.id);
    assert!(second.next.is_none());
    assert_eq!(first.items[0].answers.len(), 1);
    assert_eq!(second.items[0].answers.len(), 1);
}

#[test]
fn out_of_order_revisions_recompute_only_public_heads_and_survive_rebuilds() {
    let dir = tempdir().unwrap();
    let other = tempdir().unwrap();
    let author = Store::open(dir.path()).unwrap();
    let follower = Store::open(other.path()).unwrap();
    let question = author
        .publish_question_post(POLL.into(), None, poll("multiple"), "q")
        .unwrap();
    let answer = author
        .publish_question_post(VOTE.into(), Some(question.id.clone()), vote(&["a"]), "a")
        .unwrap();
    let malformed = author
        .revise(
            vec![answer.id.clone()],
            "removed interaction".into(),
            vec![],
            None,
        )
        .unwrap();
    let fixed = author
        .revise_interactive(
            vec![malformed.id.clone()],
            "Books".into(),
            vec![],
            None,
            Some(vote(&["b"])),
        )
        .unwrap();
    let totals = || follower.question_totals(&question.id).unwrap();
    follower.receive_public(&fixed).unwrap();
    follower.receive_public(&answer).unwrap();
    assert!(follower.question_totals(&question.id).is_err());
    follower.receive_public(&question).unwrap();
    assert_eq!(totals().counts["a"], 1);
    follower.receive_public(&malformed).unwrap();
    let resolved = totals();
    assert_eq!(resolved.total, 1);
    assert_eq!(resolved.counts["b"], 1);
    assert_eq!(resolved.counts["a"], 0);
    let fork = author
        .revise_interactive(
            vec![answer.id.clone()],
            VOTE.into(),
            vec![],
            None,
            Some(vote(&["a"])),
        )
        .unwrap();
    follower.receive_public(&fork).unwrap();
    assert_eq!((totals().total, totals().unresolved), (0, 1));
    assert_eq!(totals().counts["b"], 0);
    let merge = author
        .revise_interactive(
            vec![fixed.id, fork.id],
            VOTE.into(),
            vec![],
            None,
            Some(vote(&["a"])),
        )
        .unwrap();
    follower.receive_public(&merge).unwrap();
    assert_eq!((totals().total, totals().unresolved), (1, 0));
    assert_eq!(totals().counts["a"], 1);
    let invalid = author
        .revise(vec![merge.id], "not an answer".into(), vec![], None)
        .unwrap();
    follower.receive_public(&invalid).unwrap();
    assert_eq!((totals().total, totals().unresolved), (0, 1));
    let before = totals();
    follower.rebuild_index().unwrap();
    assert_eq!(before, totals());
    drop(follower);
    std::fs::remove_file(other.path().join("mdt.sqlite")).unwrap();
    let reopened = Store::open(other.path()).unwrap();
    assert_eq!(before, reopened.question_totals(&question.id).unwrap());
}

#[test]
fn incremental_prompt_visibility_and_upgrade_from_earlier_projection() {
    let dir = tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    let q = store
        .publish_question_post(POLL.into(), None, poll("multiple"), "poll")
        .unwrap();
    store
        .publish_question_post(VOTE.into(), Some(q.id.clone()), vote(&["a"]), "vote")
        .unwrap();
    assert_eq!(page(&store, json!({})).items[0].totals.total, 1);
    store
        .revise_locally(vec![q.id.clone()], "a private draft".into(), vec![])
        .unwrap();
    assert_eq!(page(&store, json!({})).items[0].post.id, q.id);
    let newer = store
        .revise_interactive(
            vec![q.id.clone()],
            TEXT.into(),
            vec![],
            None,
            Some(poll("text")),
        )
        .unwrap();
    let latest = page(&store, json!({"scope":"asked"}));
    assert_eq!(latest.total, 1);
    assert_eq!(latest.items[0].post.id, newer.id);
    assert_eq!(latest.items[0].totals.total, 0);
    let earlier = page(&store, json!({"scope":"answered"}));
    assert_eq!(earlier.items[0].post.id, q.id);
    assert!(!earlier.items[0].current);
    assert_eq!(earlier.items[0].totals.total, 1);
    drop(store);

    // Simulate an older projection without the cached current column.
    let db = rusqlite::Connection::open(dir.path().join("mdt.sqlite")).unwrap();
    db.execute_batch("DROP TABLE question_docs; CREATE TABLE question_docs(id TEXT PRIMARY KEY, original INTEGER);").unwrap();
    drop(db);
    let store = Store::open(dir.path()).unwrap();
    assert_eq!(store.question_totals(&q.id).unwrap().counts["a"], 1);
    assert_eq!(page(&store, json!({})).items[0].post.id, newer.id);
    assert!(!page(&store, json!({"scope":"detail","id":q.id})).items[0].current);
}

#[test]
fn large_answer_pages_advance_with_bounded_bodies_and_full_tallies() {
    let dir = tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    let q = store
        .publish_question_post(TEXT.into(), None, poll("text"), "ask")
        .unwrap();
    let answer = format!("{}{}", WRITTEN, "x".repeat(240 * 1024));
    for _ in 0..18 {
        receive(
            &store,
            &Identity::generate(),
            &answer,
            written_answer(),
            Some(&q),
        );
    }
    let detail = |after: Option<String>| {
        page(
            &store,
            json!({"scope":"detail","id":q.id,"after":after,"limit":50}),
        )
    };
    let first = detail(None);
    assert_eq!(first.items[0].totals.total, 18);
    assert!(first.next.is_some());
    assert!(!first.items[0].answers.is_empty());
    assert!(serde_json::to_vec(&first).unwrap().len() < 4 * 1024 * 1024);
    let second = detail(first.next);
    assert!(second.next.is_none());
    let unique = first.items[0]
        .answers
        .iter()
        .chain(&second.items[0].answers)
        .map(|a| &a.post.id)
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(unique.len(), 18);
}

#[test]
fn typed_toml_is_the_only_source_of_voting_semantics() -> anyhow::Result<()> {
    let dir = tempdir()?;
    let store = Store::open(dir.path())?;
    let q = store.publish_question_post(POLL.into(), None, poll("single"), "question")?;
    assert!(q.header.contains("[metadata.interaction]"));
    assert!(q.header.contains("[[metadata.interaction.options]]"));
    assert_eq!(q.body, POLL);
    let mut altered = q.clone();
    altered.metadata.interaction = Some(poll("multiple"));
    assert!(altered.verify().is_err());
    let mut tampered = q.to_markdown()?;
    tampered = tampered.replace("single", "multiple");
    assert!(Document::from_markdown(&tampered).is_err());

    // An old marker pasted into a thread is just prose. It may not take a slot.
    let old = r#"<!--mdt-answer:{"v":1,"profile":true,"choice_ids":["a"]}-->

Art"#;
    store.publish(old.into(), Some(q.id.clone()))?;
    store.publish(
        "<!--mdt-question:{\"v\":1,\"mode\":\"text\"}-->\n\nA plain comment".into(),
        None,
    )?;
    assert_eq!(store.questions()?.len(), 1);
    assert_eq!(store.question_totals(&q.id)?.total, 0);
    assert!(
        store
            .publish_question_post(
                "Art and books".into(),
                Some(q.id.clone()),
                vote(&["a", "b"]),
                "both"
            )
            .is_err()
    );
    assert!(
        store
            .publish_question_post(
                "Words".into(),
                Some(q.id.clone()),
                written_answer(),
                "words"
            )
            .is_err()
    );
    let answer = store.publish_question_post(
        "I prefer the gallery.".into(),
        Some(q.id.clone()),
        vote(&["a"]),
        "answer",
    )?;
    assert!(answer.header.contains("[metadata.interaction]"));
    assert!(answer.body.starts_with("I prefer"));
    assert_eq!(store.question_totals(&q.id)?.counts["a"], 1);
    // A structurally valid ballot from an unrelated question is not eligible.
    receive(
        &store,
        &Identity::generate(),
        "Other",
        vote(&["missing"]),
        Some(&q),
    );
    assert_eq!(store.question_totals(&q.id)?.total, 1);
    Ok(())
}

#[test]
fn typed_fields_are_strict_before_a_question_is_available() {
    let id = "a".repeat(64);
    for bad in [
        "",
        "a-b",
        "1a",
        "_",
        "constructor",
        "B",
        "abcdefghijklmnopqrstuvwxyz1234567",
    ] {
        assert!(vote(&[bad]).validate("x", Some(&id)).is_err(), "{bad}");
    }
    assert!(vote(&["a", "a"]).validate("x", Some(&id)).is_err());
    assert!(vote(&["a"]).validate("x", None).is_err());
    assert!(poll("text").validate("  ", None).is_err());
    assert!(poll("unsupported").validate("Q", None).is_err());
    let Interaction::Question(mut data) = poll("single") else {
        unreachable!()
    };
    for bad in ["", " ", "control\n", &"é".repeat(61)] {
        data.options[0].label = bad.into();
        assert!(
            Interaction::Question(data.clone())
                .validate("Q", None)
                .is_err()
        );
    }
    for raw in [
        json!({"kind":"question","mode":"text","v":1,"future":true}),
        json!({"kind":"answer","profile":true,"v":1,"future":true}),
        json!({"kind":"poll_report","scope":"public_local","v":1,"respondents":1,"counts":{"a":1,"b":0},"unresolved":0,"future":true}),
        json!({"kind":"future","v":1}),
    ] {
        assert!(serde_json::from_value::<Interaction>(raw).is_err());
    }
    let plain = serde_json::to_value(written_answer()).unwrap();
    assert!(plain.get("choice_ids").is_none());
    let text: Interaction = serde_json::from_value(
        json!({"kind":"question","v":1,"mode":"text","prompt":"Why?","scope":"shared"}),
    )
    .unwrap();
    assert_eq!(serde_json::to_value(text).unwrap()["options"], json!([]));
}
