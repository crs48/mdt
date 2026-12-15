use mdt_core::{Document, Store};
use tempfile::tempdir;

const QUESTION: &str = r#"<!--mdt-question:{"v":1,"mode":"single","options":[{"id":"a","label":"Art"},{"id":"b","label":"Books"}]}-->

Pick one"#;

const ANSWER: &str = r#"<!--mdt-answer:{"v":1,"profile":false,"choice_ids":["a"]}-->

This explanation should stay out of the report."#;

#[test]
fn a_file_needs_only_the_question_and_a_trusted_key() {
    let root = tempdir().unwrap();
    let alice = Store::open(&root.path().join("alice")).unwrap();
    let bob = Store::open(&root.path().join("bob")).unwrap();
    let reader = Store::open(&root.path().join("reader")).unwrap();
    let q = alice
        .publish_question_post(QUESTION.into(), None, "q")
        .unwrap();
    bob.receive_public(&q).unwrap();
    let vote = bob
        .publish_question_post(ANSWER.into(), Some(q.id.clone()), "answer")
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
        .publish_question_post(QUESTION.into(), None, "other")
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
        .publish_question_post(QUESTION.into(), None, "q")
        .unwrap();
    peer.receive_public(&q).unwrap();
    let signer = peer.identity().public_key();
    let original = peer.publish_poll_report(&q.id, "first").unwrap();
    peer.publish_question_post(ANSWER.into(), Some(q.id.clone()), "answer")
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
        .publish_question_post(QUESTION.into(), None, "q")
        .unwrap();
    peer.publish_question_post(ANSWER.into(), Some(q.id.clone()), "answer")
        .unwrap();
    let doc = Document::from_markdown(&peer.sign_poll_report(&q.id).unwrap()).unwrap();
    for (from, to) in [
        ("public_local", "global"),
        (r#""a":1"#, r#""z":1"#),
        (r#""a":1"#, r#""a":1,"a":1"#),
        (r#""a":1"#, r#""a":2"#),
        (r#""b":0"#, r#""b":1"#),
        ("  Art", "  Tea"),
    ] {
        let body = doc.body.replace(from, to);
        assert_ne!(body, doc.body);
        let file = Document::create(peer.identity(), "Peer", body, Some(q.id.clone()), None)
            .unwrap()
            .to_markdown()
            .unwrap();
        assert!(
            peer.verify_poll_report(&q.id, &q.metadata.author, &file)
                .is_err()
        );
    }
}

#[test]
fn multiple_choices_count_respondents_once_and_free_text_is_never_exported() {
    let root = tempdir().unwrap();
    let peer = Store::open(root.path()).unwrap();
    let q = peer
        .publish_question_post(QUESTION.replace("single", "multiple"), None, "q")
        .unwrap();
    let answer = ANSWER.replace(r#"["a"]"#, r#"["a","b"]"#);
    peer.publish_question_post(answer, Some(q.id.clone()), "answer")
        .unwrap();
    let file = peer.sign_poll_report(&q.id).unwrap();
    let report = peer
        .verify_poll_report(&q.id, &q.metadata.author, &file)
        .unwrap();
    assert_eq!(report.respondents, 1);
    assert_eq!(report.counts["a"] + report.counts["b"], 2);
    let text = peer
        .publish_question_post(
            "<!--mdt-question:{\"v\":1,\"mode\":\"text\"}-->\n\nWhy?".into(),
            None,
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
        .publish_question_post(QUESTION.into(), None, "q")
        .unwrap();
    // Simulate two disconnected devices publishing with the same signing key.
    let reply = || peer.publish(ANSWER.into(), Some(q.id.clone())).unwrap();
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
    Ok(())
}
