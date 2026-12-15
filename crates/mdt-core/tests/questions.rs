use mdt_core::Store;
use tempfile::tempdir;
#[test]
fn exact_questions_and_one_public_answer_per_key() {
    let a = tempdir().unwrap();
    let b = tempdir().unwrap();
    let alice = Store::open(a.path()).unwrap();
    let bob = Store::open(b.path()).unwrap();
    let prompt = "<!--mdt-question:{\"v\":1,\"mode\":\"single\",\"options\":[{\"id\":\"a\",\"label\":\"A\"},{\"id\":\"b\",\"label\":\"B\"}]}-->\n\nPick one";
    let answer = "<!--mdt-answer:{\"v\":1,\"profile\":true,\"choice_ids\":[\"a\"]}-->\n\nA";
    let q = alice
        .publish_question_post(prompt.into(), None, "question")
        .unwrap();
    let publish = |key| alice.publish_question_post(answer.into(), Some(q.id.clone()), key);
    let own = publish("answer").unwrap();
    assert_eq!(own.id, publish("answer").unwrap().id);
    assert!(publish("duplicate").is_err());
    alice.withdraw(&own.id, String::new()).unwrap();
    let reply = || bob.publish(answer.into(), Some(q.id.clone())).unwrap();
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
        .revise(
            vec![q.id.clone()],
            prompt.replace("Pick one", "Choose"),
            vec![],
            None,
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
        .revise(vec![first.id.clone()], answer.into(), vec![], None)
        .unwrap();
    let fork2 = bob
        .revise(vec![first.id], answer.into(), vec![], None)
        .unwrap();
    assert_eq!(count(&bob), 0);
    bob.revise(vec![fork1.id, fork2.id], answer.into(), vec![], None)
        .unwrap();
    assert_eq!(count(&bob), 1);
    alice.withdraw(&q.id, String::new()).unwrap();
    assert!(alice.questions().unwrap().is_empty());
}

#[test]
fn multiple_choice_checks_membership_and_keeps_one_ballot() {
    let dir = tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    let question=store.publish_question_post(
        r#"<!--mdt-question:{"v":1,"mode":"multiple","options":[{"id":"a","label":"Art"},{"id":"b","label":"Books"}]}-->

Interests?"#.into(),None,"ask").unwrap();
    let vote = |ids: &str| {
        store.publish_question_post(
            format!(
                r#"<!--mdt-answer:{{"v":1,"choice_ids":{ids},"profile":false}}-->

My interests"#
            ),
            Some(question.id.clone()),
            "vote",
        )
    };
    for invalid in ["[]", r#"["a","a"]"#, r#"["missing"]"#] {
        assert!(vote(invalid).is_err());
    }
    let post = vote(r#"["a","b"]"#).unwrap();
    let results = store.questions().unwrap();
    assert_eq!(results[0].answers.len(), 1);
    assert_eq!(results[0].answers[0].post.id, post.id);
    assert!(results[0].answers[0].selection.is_some());
}

use mdt_core::{Document, Identity, questions::QuestionPage};
use serde_json::{Value, json};

const POLL: &str = r#"<!--mdt-question:{"v":1,"mode":"multiple","options":[{"id":"a","label":"Art"},{"id":"b","label":"Books"}]}-->

Interests?"#;
const TEXT: &str = "<!--mdt-question:{\"v\":1,\"mode\":\"text\"}-->\n\nHow was your day?";
const VOTE: &str = "<!--mdt-answer:{\"v\":1,\"profile\":true,\"choice_ids\":[\"a\"]}-->\n\nArt";
const WRITTEN: &str = "<!--mdt-answer:{\"v\":1,\"profile\":false}-->\n\nVery nice.";

fn receive(store: &Store, who: &Identity, body: &str, parent: Option<&Document>) -> Document {
    let doc =
        Document::create(who, "Peer", body.into(), parent.map(|p| p.id.clone()), None).unwrap();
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
            .publish_question_post(POLL.into(), Some("a".repeat(64)), "missing")
            .is_err()
    );
    let question = store
        .publish_question_post(POLL.into(), Some(parent.id.clone()), "q")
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
        .publish_question_post(VOTE.into(), Some(question.id.clone()), "vote")
        .unwrap();
    let a = receive(&store, &Identity::generate(), VOTE, Some(&question));
    let b = receive(&store, &Identity::generate(), VOTE, Some(&question));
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
            .publish_question_post(TEXT.into(), Some(question.id), "gone")
            .is_err()
    );
}

#[test]
fn profiles_and_comparisons_page_across_the_complete_answer_sets() {
    let dir = tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    let peer = Identity::generate();
    let asked = |body| receive(&store, &peer, body, None);
    let same = asked(POLL);
    let different = asked(POLL);
    let mine = asked(POLL);
    let theirs = asked(POLL);
    let written = asked(TEXT);
    let _neither = asked(TEXT);
    let both = VOTE.replace("[\"a\"]", "[\"a\",\"b\"]");
    let reversed = VOTE.replace("[\"a\"]", "[\"b\",\"a\"]");
    let my_vote = |q: &Document, v: &str| {
        store
            .publish_question_post(v.into(), Some(q.id.clone()), &q.id)
            .unwrap()
    };
    my_vote(&same, &both);
    my_vote(&different, &both);
    my_vote(&mine, VOTE);
    my_vote(&written, WRITTEN);
    receive(&store, &peer, &reversed, Some(&same));
    receive(&store, &peer, VOTE, Some(&different));
    receive(&store, &peer, VOTE, Some(&theirs));
    receive(&store, &peer, WRITTEN, Some(&written));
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
        .publish_question_post(POLL.into(), None, "q")
        .unwrap();
    let answer = author
        .publish_question_post(VOTE.into(), Some(question.id.clone()), "a")
        .unwrap();
    let malformed = author
        .revise(
            vec![answer.id.clone()],
            "removed marker".into(),
            vec![],
            None,
        )
        .unwrap();
    let fixed = author
        .revise(
            vec![malformed.id.clone()],
            VOTE.replace("[\"a\"]", "[\"b\"]"),
            vec![],
            None,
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
        .revise(vec![answer.id.clone()], VOTE.into(), vec![], None)
        .unwrap();
    follower.receive_public(&fork).unwrap();
    assert_eq!((totals().total, totals().unresolved), (0, 1));
    assert_eq!(totals().counts["b"], 0);
    let merge = author
        .revise(vec![fixed.id, fork.id], VOTE.into(), vec![], None)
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
        .publish_question_post(POLL.into(), None, "poll")
        .unwrap();
    store
        .publish_question_post(VOTE.into(), Some(q.id.clone()), "vote")
        .unwrap();
    assert_eq!(page(&store, json!({})).items[0].totals.total, 1);
    store
        .revise_locally(vec![q.id.clone()], "a private draft".into(), vec![])
        .unwrap();
    assert_eq!(page(&store, json!({})).items[0].post.id, q.id);
    let newer = store
        .revise(vec![q.id.clone()], TEXT.into(), vec![], None)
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
        .publish_question_post(TEXT.into(), None, "ask")
        .unwrap();
    let answer = format!("{}{}", WRITTEN, "x".repeat(240 * 1024));
    for _ in 0..18 {
        receive(&store, &Identity::generate(), &answer, Some(&q));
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
