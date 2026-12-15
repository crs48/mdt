use mdt_core::{
    Document, Store,
    questions::{Interaction, OptionLabel, Prompt, Selection},
};
use tempfile::tempdir;

const QUESTION: &str = "Pick one\n\n- Art\n- Books";
const ANSWER: &str = "This explanation should stay out of the report.";

fn poll(mode: &str) -> Interaction {
    Interaction::Question(Prompt {
        prompt: "Pick one".into(),
        scope: "independent".into(),
        reuse_of: None,
        v: 1,
        mode: mode.into(),
        options: [("a", "Art"), ("b", "Books")]
            .into_iter()
            .map(|(id, label)| OptionLabel {
                id: id.into(),
                label: label.into(),
            })
            .collect(),
    })
}
fn ballot(ids: &[&str]) -> Interaction {
    Interaction::Answer(Selection {
        v: 1,
        profile: false,
        choice_ids: Some(ids.iter().map(|id| (*id).to_owned()).collect()),
    })
}

#[test]
fn a_file_needs_only_the_question_and_a_trusted_key() {
    let root = tempdir().unwrap();
    let alice = Store::open(&root.path().join("alice")).unwrap();
    let bob = Store::open(&root.path().join("bob")).unwrap();
    let reader = Store::open(&root.path().join("reader")).unwrap();
    let q = alice
        .publish_question_post(QUESTION.into(), None, poll("single"), "q")
        .unwrap();
    bob.receive_public(&q).unwrap();
    let vote = bob
        .publish_question_post(ANSWER.into(), Some(q.id.clone()), ballot(&["a"]), "answer")
        .unwrap();
    alice.receive_public(&vote).unwrap();

    let signer = &q.metadata.author;
    let file = alice.sign_poll_report(&q.id).unwrap();
    let doc = Document::from_markdown(&file).unwrap();
    assert_eq!(doc.metadata.reply_to.as_ref(), Some(&q.id));
    assert!(!file.contains("explanation"));
    assert!(!file.contains(&vote.metadata.author));
    assert!(!file.contains(&vote.id));
    assert!(alice.get(&doc.id).unwrap().is_none());
    assert!(reader.verify_poll_report(&q.id, signer, &file).is_err());

    reader.receive_public(&q).unwrap();
    let report = reader.verify_poll_report(&q.id, signer, &file).unwrap();
    assert_eq!(report.id, doc.id);
    assert_eq!(report.author, *signer);
    assert_eq!(report.created_at, doc.metadata.created_at);
    assert_eq!(report.scope, "public_local");
    assert_eq!(report.respondents, 1);
    assert_eq!(report.unresolved, 0);
    assert_eq!(report.counts["a"], 1);
    assert_eq!(report.counts["b"], 0);
    assert!(reader.get(&vote.id).unwrap().is_none());
    assert!(reader.get(&doc.id).unwrap().is_none());
    assert_eq!(reader.question_totals(&q.id).unwrap().total, 0);

    let other = reader
        .publish_question_post(QUESTION.into(), None, poll("single"), "other")
        .unwrap();
    assert!(reader.verify_poll_report(&other.id, signer, &file).is_err());
    assert!(
        reader
            .verify_poll_report(&q.id, &vote.metadata.author, &file)
            .is_err()
    );
    assert!(
        reader
            .verify_poll_report(&q.id, signer, &file.replace("Art", "Tea"))
            .is_err()
    );
    reader.block(signer).unwrap();
    assert!(reader.verify_poll_report(&q.id, signer, &file).is_err());
}

#[test]
fn published_snapshots_are_replayable_separate_replies_and_honor_withdrawals() {
    let root = tempdir().unwrap();
    let alice = Store::open(&root.path().join("alice")).unwrap();
    let peer = Store::open(&root.path().join("peer")).unwrap();
    let q = alice
        .publish_question_post(QUESTION.into(), None, poll("single"), "q")
        .unwrap();
    peer.receive_public(&q).unwrap();
    let signer = peer.identity().public_key();
    let original = peer.publish_poll_report(&q.id, "first").unwrap();
    peer.publish_question_post(ANSWER.into(), Some(q.id.clone()), ballot(&["a"]), "answer")
        .unwrap();
    assert_eq!(
        peer.publish_poll_report(&q.id, "first").unwrap().id,
        original.id
    );
    peer.set_setting("draft", "Keep writing").unwrap();
    let latest = peer.publish_poll_report(&q.id, "latest").unwrap();
    assert_eq!(
        peer.setting("draft").unwrap().as_deref(),
        Some("Keep writing")
    );
    assert_ne!(original.id, latest.id);
    for (doc, count) in [(&original, 0), (&latest, 1)] {
        alice.receive_public(doc).unwrap();
        let snapshot = alice.read_poll_report(&q.id, &signer, &doc.id).unwrap();
        assert_eq!(snapshot.respondents, count);
        assert_eq!(
            snapshot,
            alice
                .verify_poll_report(&q.id, &signer, &doc.to_markdown().unwrap())
                .unwrap()
        );
    }
    let local = alice.question_totals(&q.id).unwrap();
    assert_eq!((local.total, local.unresolved), (0, 0));
    let notice = peer.withdraw(&latest.id, String::new()).unwrap().0;
    alice.receive_public(&notice).unwrap();
    assert!(alice.read_poll_report(&q.id, &signer, &latest.id).is_err());
    assert!(peer.publish_poll_report(&q.id, "latest").is_err());
    let offline = Store::open(&root.path().join("offline")).unwrap();
    offline.receive_public(&q).unwrap();
    offline.receive_public(&notice).unwrap();
    assert!(
        offline
            .verify_poll_report(&q.id, &signer, &latest.to_markdown().unwrap())
            .is_err()
    );
}

#[test]
fn even_valid_signatures_require_consistent_data_and_readable_text() {
    let root = tempdir().unwrap();
    let peer = Store::open(root.path()).unwrap();
    let q = peer
        .publish_question_post(QUESTION.into(), None, poll("single"), "q")
        .unwrap();
    peer.publish_question_post(ANSWER.into(), Some(q.id.clone()), ballot(&["a"]), "answer")
        .unwrap();
    let doc = Document::from_markdown(&peer.sign_poll_report(&q.id).unwrap()).unwrap();
    let Some(Interaction::PollReport(snapshot)) = doc.metadata.interaction.clone() else {
        panic!("missing poll report");
    };
    assert!(doc.header.contains("[metadata.interaction.counts]"));
    assert!(doc.body.starts_with("## Poll results"));
    let sign = |claim, body| {
        Document::create_interactive(
            peer.identity(),
            "Peer",
            body,
            Some(q.id.clone()),
            Interaction::PollReport(claim),
        )
    };
    // Structurally invalid claims fail even without a copy of the poll.
    let mut invalid = snapshot.clone();
    invalid.scope = "global".into();
    assert!(sign(invalid, doc.body.clone()).is_err());
    let mut excessive = snapshot.clone();
    excessive.counts.insert("a".into(), 2);
    assert!(sign(excessive, doc.body.clone()).is_err());
    let mut too_few = snapshot.clone();
    too_few.counts.insert("a".into(), 0);
    assert!(sign(too_few, doc.body.clone()).is_err());
    // A differently keyed count map, a multiple-selection claim for a
    // single-choice poll, and a misleading body can all be signed. Only
    // the exact prompt supplies the remaining context for verification.
    let mut wrong = snapshot.clone();
    wrong.counts.remove("a");
    wrong.counts.insert("z".into(), 1);
    let mut multiple = snapshot.clone();
    multiple.counts.insert("b".into(), 1);
    for (claim, body) in [
        (wrong, doc.body.clone()),
        (multiple, doc.body.clone()),
        (snapshot, doc.body.replace("  Art", "  Tea")),
    ] {
        let file = sign(claim, body).unwrap().to_markdown().unwrap();
        assert!(
            peer.verify_poll_report(&q.id, &q.metadata.author, &file)
                .is_err()
        );
    }
    let comment =
        Document::create(peer.identity(), "Peer", doc.body, Some(q.id.clone()), None).unwrap();
    assert!(
        peer.verify_poll_report(&q.id, &q.metadata.author, &comment.to_markdown().unwrap())
            .is_err()
    );
}

#[test]
fn multiple_choices_count_respondents_once_and_free_text_is_never_exported() {
    let root = tempdir().unwrap();
    let peer = Store::open(root.path()).unwrap();
    let q = peer
        .publish_question_post(QUESTION.into(), None, poll("multiple"), "q")
        .unwrap();
    peer.publish_question_post(
        ANSWER.into(),
        Some(q.id.clone()),
        ballot(&["a", "b"]),
        "answer",
    )
    .unwrap();
    let file = peer.sign_poll_report(&q.id).unwrap();
    let report = peer
        .verify_poll_report(&q.id, &q.metadata.author, &file)
        .unwrap();
    assert_eq!(report.respondents, 1);
    assert_eq!(report.counts["a"] + report.counts["b"], 2);
    let text = peer
        .publish_question_post(
            "Why?".into(),
            None,
            Interaction::Question(Prompt {
                prompt: "Why?".into(),
                scope: "independent".into(),
                reuse_of: None,
                v: 1,
                mode: "text".into(),
                options: vec![],
            }),
            "text",
        )
        .unwrap();
    assert!(peer.sign_poll_report(&text.id).is_err());
}

#[test]
fn conflicting_answers_are_excluded_and_snapshots_do_not_change_after_resolution() {
    let root = tempdir().unwrap();
    let peer = Store::open(root.path()).unwrap();
    let q = peer
        .publish_question_post(QUESTION.into(), None, poll("single"), "q")
        .unwrap();
    // Simulate two disconnected devices publishing with the same signing key.
    let reply = || {
        let doc = Document::create_interactive(
            peer.identity(),
            "Peer",
            ANSWER.into(),
            Some(q.id.clone()),
            ballot(&["a"]),
        )
        .unwrap();
        peer.receive_public(&doc).unwrap();
        doc
    };
    reply();
    let duplicate = reply();
    let snapshot = peer.sign_poll_report(&q.id).unwrap();
    peer.withdraw(&duplicate.id, String::new()).unwrap();
    assert_eq!(peer.question_totals(&q.id).unwrap().total, 1);
    let report = peer
        .verify_poll_report(&q.id, &q.metadata.author, &snapshot)
        .unwrap();
    assert_eq!((report.respondents, report.unresolved), (0, 1));
    assert_eq!(report.counts["a"], 0);
}

#[test]
fn documented_portable_files_round_trip_with_and_without_the_underlying_ballots()
-> anyhow::Result<()> {
    let root = tempdir()?;
    let reader = Store::open(root.path())?;
    let plain = Document::from_markdown(include_str!("../../../docs/examples/questions/post.mdt"))?;
    let poll = Document::from_markdown(include_str!(
        "../../../docs/examples/questions/question.mdt"
    ))?;
    let report = include_str!("../../../docs/examples/questions/report.mdt");
    reader.receive_public(&plain)?;
    reader.receive_public(&poll)?;
    let claim = reader.verify_poll_report(&poll.id, &poll.metadata.author, report)?;
    assert_eq!(claim.respondents, 2);
    assert_eq!(reader.question_totals(&poll.id)?.total, 0);
    for file in [
        include_str!("../../../docs/examples/questions/answer.mdt"),
        include_str!("../../../docs/examples/questions/other.mdt"),
    ] {
        let reply = Document::from_markdown(file)?;
        assert_eq!(reply.metadata.reply_to.as_ref(), Some(&poll.id));
        reader.receive_public(&reply)?;
    }
    let checked = reader.question_totals(&poll.id)?;
    assert_eq!(checked.total, claim.respondents);
    assert_eq!(checked.counts, claim.counts);
    assert_eq!(reader.question_page(Default::default())?.total, 1);
    let copy = Document::from_markdown(include_str!("../../../docs/examples/questions/reuse.mdt"))?;
    let independent = Document::from_markdown(include_str!(
        "../../../docs/examples/questions/independent.mdt"
    ))?;
    assert_eq!(copy.metadata.reply_to.as_ref(), Some(&plain.id));
    reader.receive_public(&copy)?;
    reader.receive_public(&independent)?;
    assert_eq!(reader.question_page(Default::default())?.total, 2);
    assert_eq!(reader.question_totals(&copy.id)?, checked);
    assert_eq!(reader.question_totals(&independent.id)?.total, 0);
    let grouped = include_str!("../../../docs/examples/questions/shared-report.mdt");
    let claim = reader.verify_poll_report(&copy.id, &poll.metadata.author, grouped)?;
    assert_eq!(claim.question_ids.len(), 2);
    assert_eq!(claim.counts, checked.counts);
    assert!(
        reader
            .verify_poll_report(&independent.id, &poll.metadata.author, grouped)
            .is_err()
    );
    Ok(())
}
