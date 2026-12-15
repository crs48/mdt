use anyhow::Result;
use mdt_core::{
    Document, Identity, Store,
    questions::{Interaction, OptionLabel, Prompt, QuestionPage, Selection},
};
use serde_json::{Value, json};
use tempfile::tempdir;

const TITLE: &str = "How do you unwind?";
fn prompt(scope: &str) -> Prompt {
    Prompt {
        v: 1,
        scope: scope.into(),
        prompt: TITLE.into(),
        reuse_of: None,
        mode: "multiple".into(),
        options: [("read", "Books"), ("walk", "A walk")]
            .into_iter()
            .map(|(id, label)| OptionLabel {
                id: id.into(),
                label: label.into(),
            })
            .collect(),
    }
}
fn ask(store: &Store, q: Prompt, key: &str) -> Result<Document> {
    store.publish_question_post(
        format!("Commentary for {key}"),
        None,
        Interaction::Question(q),
        key,
    )
}
fn ballot(ids: &[&str]) -> Interaction {
    Interaction::Answer(Selection {
        v: 1,
        profile: true,
        choice_ids: (!ids.is_empty()).then(|| ids.iter().map(|id| id.to_string()).collect()),
    })
}
fn vote(store: &Store, q: &Document, choices: &[&str], key: &str) -> Result<Document> {
    store.publish_question_post("My choice".into(), Some(q.id.clone()), ballot(choices), key)
}
fn page(store: &Store, query: Value) -> Result<QuestionPage> {
    store.question_page(serde_json::from_value(query)?)
}
fn copy_to(store: &Store, posts: &[&Document]) -> Result<()> {
    for p in posts {
        store.receive_public(p)?;
    }
    Ok(())
}

#[test]
fn fingerprint_is_portable_and_stricter_than_search() {
    let q = prompt("shared");
    assert_eq!(
        q.fingerprint(),
        "9f136ede769b551370a8876b4609da3f6feee794ffb92e02123dab6657f38558"
    );
    let mut copy = prompt("independent");
    assert_eq!(q.fingerprint(), copy.fingerprint());
    assert_ne!(q.pool_id("a"), copy.pool_id("a"));
    copy.reuse_of = Some("1".repeat(64));
    assert_eq!(q.fingerprint(), copy.fingerprint());
    assert!(
        Interaction::Question(copy.clone())
            .validate("x", None)
            .is_err()
    );
    copy.scope = "shared".into();
    assert_eq!(q.pool_id("a"), copy.pool_id("b"));
    for change in ["case", "negation", "order", "mode", "id", "label"] {
        let mut changed = q.clone();
        match change {
            "case" => changed.prompt = TITLE.to_uppercase(),
            "negation" => changed.prompt = "How do you avoid unwinding?".into(),
            "order" => changed.options.reverse(),
            "mode" => changed.mode = "single".into(),
            "id" => changed.options[0].id = "books".into(),
            _ => changed.options[0].label = "Comics".into(),
        };
        assert_ne!(changed.fingerprint(), q.fingerprint(), "{change}");
    }
    for bad in ["", " leading", "line\nbreak", "\u{2028}", &"a".repeat(1201)] {
        let mut bad_prompt = q.clone();
        bad_prompt.prompt = bad.into();
        assert!(
            Interaction::Question(bad_prompt)
                .validate("x", None)
                .is_err()
        );
    }
}

#[test]
fn local_suggestions_credit_each_asker_and_keep_the_new_thread() -> Result<()> {
    let dir = tempdir()?;
    let alice = Store::open(&dir.path().join("a"))?;
    let bob = Store::open(&dir.path().join("b"))?;
    let q = prompt("shared");
    let a = ask(&alice, q.clone(), "first")?;
    let separate = ask(&alice, prompt("independent"), "unrelated")?;
    copy_to(&bob, &[&separate, &a])?;
    let lookup = |text: &str| bob.question_matches(text, &q.mode, q.options.clone());
    let suggestions = lookup(TITLE)?;
    assert_eq!(suggestions.len(), 1);
    let first = &suggestions[0];
    assert!(first.exact && !first.answered && first.askers == 1);
    assert_eq!(first.id, a.id);
    let cosmetic = lookup("HOW  do You UNWIND!")?;
    assert_eq!(cosmetic.len(), 1);
    assert!(!cosmetic[0].exact);
    assert_eq!(lookup("How do you unw")?[0].id, a.id);
    assert!(lookup("  ")?.is_empty());
    assert!(lookup("\" OR * NOT : !")?.is_empty());
    assert!(lookup("Commentary for first")?.is_empty());
    let root = bob.publish("This weekend".into(), None)?;
    let mut reuse = q.clone();
    reuse.reuse_of = Some(separate.id.clone());
    assert!(ask(&bob, reuse.clone(), "private-pool").is_err());
    reuse.reuse_of = Some(a.id.clone());
    let mut changed = reuse.clone();
    changed.options.swap(0, 1);
    assert!(ask(&bob, changed, "wrong").is_err());
    let b = bob.publish_question_post(
        "On the road".into(),
        Some(root.id.clone()),
        Interaction::Question(reuse),
        "copy",
    )?;
    assert_eq!(b.metadata.reply_to.as_ref(), Some(&root.id));
    let detail = page(&bob, json!({"scope":"detail","id":b.id}))?
        .items
        .remove(0);
    assert_eq!(detail.post.id, b.id);
    assert_eq!(detail.answer_to, a.id);
    assert_eq!((detail.askers, detail.instances), (2, 2));
    assert_eq!(page(&bob, json!({}))?.total, 2);
    let asked = page(&bob, json!({"scope":"asked","person":b.metadata.author}))?;
    assert_eq!(asked.total, 1);
    assert_eq!(asked.items[0].post.id, b.id);
    vote(&bob, &a, &["walk"], "v")?;
    assert!(vote(&bob, &b, &["read"], "duplicate").is_err());
    let after = lookup(TITLE)?;
    assert_eq!(after.len(), 1);
    assert!(after[0].answered && after[0].askers == 2 && after[0].total == 1);
    assert_eq!(after[0].id, a.id);
    let badges = bob.question_badges(&[a.id.clone(), b.id.clone(), separate.id.clone()])?;
    assert!(badges[&a.id].answered && badges[&b.id].answered);
    assert!(!badges[&separate.id].answered);
    assert_eq!(
        page(&bob, json!({"scope":"unanswered"}))?.items[0].post.id,
        separate.id
    );
    vote(&bob, &separate, &["read"], "standalone")?;
    assert_eq!(bob.question_totals(&separate.id)?.counts["walk"], 0);
    assert_eq!(bob.question_totals(&b.id)?.counts["walk"], 1);
    bob.block(&a.metadata.author)?;
    assert_eq!(lookup(TITLE)?[0].id, b.id);
    assert_eq!(bob.question_totals(&b.id)?.total, 0);
    assert_eq!(
        page(&bob, json!({"scope":"detail","id":b.id}))?.items[0].answer_to,
        b.id
    );
    bob.withdraw(&b.id, String::new())?;
    assert!(lookup(TITLE)?.is_empty());
    Ok(())
}

#[test]
fn exact_shared_copies_converge_offline_without_duplicate_profile_rows() -> Result<()> {
    let dir = tempdir()?;
    let alice = Store::open(&dir.path().join("a"))?;
    let bob = Store::open(&dir.path().join("b"))?;
    let a = ask(&alice, prompt("shared"), "first")?;
    let b = ask(&bob, prompt("shared"), "second")?;
    let left = vote(&alice, &a, &["walk", "read"], "left")?;
    let right = vote(&bob, &b, &["read", "walk"], "right")?;
    copy_to(&alice, &[&right, &b])?;
    copy_to(&bob, &[&a, &left])?;
    for store in [&alice, &bob] {
        assert_eq!(page(store, json!({}))?.total, 1);
        let totals = store.question_totals(&a.id)?;
        assert_eq!(totals, store.question_totals(&b.id)?);
        assert_eq!(
            (totals.total, totals.counts["read"], totals.unresolved),
            (2, 2, 0)
        );
        assert_eq!(page(store, json!({"scope":"unanswered"}))?.total, 0);
        let peer = if store.identity().public_key() == a.metadata.author {
            &b
        } else {
            &a
        };
        let compare = page(
            store,
            json!({"scope":"compare","person":peer.metadata.author}),
        )?;
        assert_eq!(compare.total, 1);
        assert_eq!(compare.comparison.unwrap().same, 1);
        assert_eq!(compare.items[0].answers.len(), 2);
    }
    // A second device with Alice's key already voted on the other copy.
    let same = Document::create_interactive(
        alice.identity(),
        "Alice",
        "Different explanation".into(),
        Some(b.id.clone()),
        ballot(&["read", "walk"]),
    )?;
    copy_to(&alice, &[&same])?;
    copy_to(&bob, &[&same])?;
    for store in [&alice, &bob] {
        assert_eq!(store.question_totals(&b.id)?.total, 2);
        assert_eq!(
            page(
                store,
                json!({"scope":"featured","person":a.metadata.author})
            )?
            .total,
            1
        );
        let detail = page(store, json!({"scope":"detail","id":a.id}))?;
        assert_eq!(
            detail.items[0]
                .answers
                .iter()
                .filter(|a| a.selection.is_some())
                .count(),
            2
        );
    }
    let conflict = alice.revise_interactive(
        vec![same.id.clone()],
        "Changed my mind".into(),
        vec![],
        None,
        Some(ballot(&["read"])),
    )?;
    bob.receive_public(&conflict)?;
    for store in [&alice, &bob] {
        let counts = store.question_totals(&a.id)?;
        assert_eq!(
            (counts.total, counts.unresolved, counts.counts["walk"]),
            (1, 1, 1)
        );
        store.rebuild_index()?;
        assert_eq!(store.question_totals(&b.id)?, counts);
    }
    let (notice, _) = alice.withdraw(&same.id, String::new())?;
    bob.receive_public(&notice)?;
    for store in [&alice, &bob] {
        let totals = store.question_totals(&a.id)?;
        assert_eq!((totals.total, totals.unresolved), (2, 0));
    }
    Ok(())
}

#[test]
fn reports_bind_every_contributing_version_and_require_no_ballot_downloads() -> Result<()> {
    let dir = tempdir()?;
    let writer = Store::open(&dir.path().join("a"))?;
    let reader = Store::open(&dir.path().join("b"))?;
    let a = ask(&writer, prompt("shared"), "1")?;
    let b = ask(&writer, prompt("shared"), "2")?;
    let c = ask(&writer, prompt("independent"), "3")?;
    let answer = vote(&writer, &a, &["walk"], "vote")?;
    let file = writer.sign_poll_report(&b.id)?;
    let signer = &a.metadata.author;
    reader.receive_public(&b)?;
    assert!(reader.verify_poll_report(&b.id, signer, &file).is_err());
    copy_to(&reader, &[&a, &c])?;
    let verified = reader.verify_poll_report(&a.id, signer, &file)?;
    assert_eq!(verified.question_ids.len(), 2);
    assert_eq!(verified.respondents, 1);
    assert_eq!(reader.question_totals(&b.id)?.total, 0);
    assert!(reader.get(&answer.id)?.is_none());
    assert!(reader.verify_poll_report(&c.id, signer, &file).is_err());
    let report = Document::from_markdown(&file)?;
    let Some(Interaction::PollReport(mut claim)) = report.metadata.interaction else {
        unreachable!()
    };
    claim.question_ids.push(c.id.clone());
    claim.question_ids.sort();
    let wrong = Document::create_interactive(
        writer.identity(),
        "Reporter",
        report.body.clone(),
        Some(a.id.clone()),
        Interaction::PollReport(claim.clone()),
    )?;
    assert!(
        reader
            .verify_poll_report(&a.id, signer, &wrong.to_markdown()?)
            .is_err()
    );
    claim.question_ids.push(c.id);
    assert!(
        Interaction::PollReport(claim)
            .validate(&report.body, Some(&a.id))
            .is_err()
    );
    let (withdrawn, _) = writer.withdraw(&b.id, String::new())?;
    reader.receive_public(&withdrawn)?;
    assert!(reader.verify_poll_report(&a.id, signer, &file).is_err());
    Ok(())
}

#[test]
fn written_answers_require_identical_text_and_ineligible_reuse_never_redirects() -> Result<()> {
    let dir = tempdir()?;
    let store = Store::open(dir.path())?;
    let mut q = prompt("shared");
    q.options.clear();
    q.mode = "text".into();
    let a = ask(&store, q.clone(), "first")?;
    let b = ask(&store, q.clone(), "second")?;
    let key = Identity::generate();
    let reply = |parent: &str, body: &str| {
        Document::create_interactive(
            &key,
            "One person",
            body.into(),
            Some(parent.into()),
            ballot(&[]),
        )
    };
    copy_to(&store, &[&reply(&a.id, "Read")?, &reply(&b.id, "Walk")?])?;
    let counts = store.question_totals(&a.id)?;
    assert_eq!((counts.total, counts.unresolved), (0, 1));
    q.prompt = "A different question".into();
    q.reuse_of = Some(a.id);
    let malicious = Document::create_interactive(
        &Identity::generate(),
        "Peer",
        "Some context".into(),
        None,
        Interaction::Question(q),
    )?;
    store.receive_public(&malicious)?;
    let detail = page(&store, json!({"scope":"detail","id":malicious.id}))?
        .items
        .remove(0);
    assert_eq!(detail.answer_to, malicious.id);
    assert_eq!(detail.instances, 1);
    Ok(())
}

#[test]
fn suggestions_are_one_per_definition_and_follow_revisions_and_withdrawals() -> Result<()> {
    let dir = tempdir()?;
    let store = Store::open(dir.path())?;
    let q = prompt("shared");
    let a = ask(&store, q.clone(), "first")?;
    let b = ask(&store, q.clone(), "again")?;
    let mut other = q.clone();
    other.prompt = "How do you unwind on vacation?".into();
    let revised = store.revise_interactive(
        vec![b.id.clone()],
        "New title".into(),
        vec![],
        None,
        Some(Interaction::Question(other.clone())),
    )?;
    let lookup = |text: &str| store.question_matches(text, &q.mode, q.options.clone());
    let both = lookup(TITLE)?;
    assert_eq!(both.len(), 2);
    assert_eq!(both[0].id, a.id);
    assert_eq!(both[0].askers, 1);
    assert_eq!(both[1].id, revised.id);
    assert!(lookup("How do you travel?")?.is_empty());
    store.withdraw(&a.id, String::new())?;
    let only = lookup(TITLE)?;
    assert_eq!(only.len(), 1);
    assert!(!only[0].exact);
    assert_eq!(only[0].id, revised.id);
    store.rebuild_index()?;
    assert_eq!(lookup(&other.prompt)?[0].id, revised.id);
    store.withdraw(&b.id, String::new())?;
    assert!(lookup(TITLE)?.is_empty());
    Ok(())
}

#[test]
fn duplicate_replies_to_the_same_shared_prompt_collapse_but_edit_forks_do_not() -> Result<()> {
    let dir = tempdir()?;
    let store = Store::open(dir.path())?;
    let shared = ask(&store, prompt("shared"), "shared")?;
    let first = vote(&store, &shared, &["walk"], "first")?;
    let duplicate = Document::create_interactive(
        store.identity(),
        "Offline device",
        "My pick".into(),
        Some(shared.id.clone()),
        ballot(&["walk"]),
    )?;
    store.receive_public(&duplicate)?;
    let totals = || store.question_totals(&shared.id).unwrap();
    assert_eq!((totals().total, totals().unresolved), (1, 0));
    let edit = |body: &str| {
        store.revise_interactive(
            vec![first.id.clone()],
            body.into(),
            vec![],
            None,
            Some(ballot(&["walk"])),
        )
    };
    edit("Edited on phone")?;
    edit("Edited on laptop")?;
    assert_eq!((totals().total, totals().unresolved), (0, 1));
    Ok(())
}
