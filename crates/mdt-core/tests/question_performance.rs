//! Run with `cargo test -p mdt-core --profile lab --test question_performance -- --ignored --nocapture`.
//! Adjust the fixture with MDT_BENCH_POSTS, MDT_BENCH_POLLS and MDT_BENCH_VOTES.
//! For a longer run, set MDT_BENCH_POSTS=10000 and MDT_BENCH_VOTES=5000.
//! The fixture uses normal public sync into a temporary profile. Timings include
//! the local read and JSON encoding, excluding signing, sync and UI rendering.
use anyhow::Result;
use mdt_core::{
    Document, Identity, Store,
    questions::{Interaction, OptionLabel, Prompt, QuestionQuery, Scope, Selection},
    store::SyncPage,
};
use std::time::Instant;

fn measure<T: serde::Serialize>(
    name: &str,
    repetitions: usize,
    read: impl Fn() -> Result<T>,
) -> Result<()> {
    let mut samples = Vec::with_capacity(repetitions);
    let mut bytes = 0;
    for _ in 0..repetitions {
        let started = Instant::now();
        bytes = serde_json::to_vec(&read()?)?.len();
        samples.push(started.elapsed());
    }
    samples.sort_unstable();
    let elapsed = samples[repetitions / 2];
    if repetitions == 1 {
        eprintln!("{name}: {elapsed:?} ({bytes} JSON bytes)");
    } else {
        eprintln!("{name}: {elapsed:?} (median of {repetitions} reads, {bytes} JSON bytes)");
    }
    Ok(())
}

#[test]
#[ignore = "creates a large synthetic library and measures elapsed time"]
fn public_question_reads() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::open(dir.path())?;
    let author = Identity::generate();
    let ask = || {
        Document::create_interactive(
            &author,
            "Author",
            "Pick one\n\n- A\n- B".into(),
            None,
            Interaction::Question(Prompt {
                prompt: "Pick one".into(),
                scope: "independent".into(),
                reuse_of: None,
                v: 1,
                mode: "single".into(),
                options: [("a", "A"), ("b", "B")]
                    .into_iter()
                    .map(|(id, label)| OptionLabel {
                        id: id.into(),
                        label: label.into(),
                    })
                    .collect(),
            }),
        )
    };
    let q = ask()?;
    let vote = || {
        Document::create_interactive(
            &Identity::generate(),
            "Voter",
            format!("A{}", "x".repeat(1024)),
            Some(q.id.clone()),
            Interaction::Answer(Selection {
                v: 1,
                profile: true,
                choice_ids: Some(vec!["a".into()]),
            }),
        )
    };
    let ordinary = || Document::create(&author, "Author", "x".repeat(1024), None, None);
    let mut cursor = 0;
    let mut sync = |count: usize, create: &dyn Fn() -> Result<Document>| -> Result<()> {
        for first in (0..count).step_by(32) {
            let posts = (first..(first + 32).min(count))
                .map(|_| create())
                .collect::<Result<Vec<_>>>()?;
            let next = cursor + posts.len() as u64;
            store.ingest_page(
                "benchmark",
                cursor,
                &SyncPage {
                    posts,
                    next,
                    more: false,
                },
            )?;
            cursor = next;
        }
        Ok(())
    };
    let scale =
        |key: &str, default: usize| std::env::var(key).ok().map_or(Ok(default), |v| v.parse());
    let posts = scale("MDT_BENCH_POSTS", 100)?;
    let polls = scale("MDT_BENCH_POLLS", 100)?.max(1);
    let votes = scale("MDT_BENCH_VOTES", 500)?;
    eprintln!("Preparing {posts} posts, {polls} polls, {votes} distinct voters on one poll");
    store.receive_public(&q)?;
    sync(polls - 1, &ask)?;
    sync(posts, &ordinary)?;
    sync(votes, &vote)?;

    let detail = || {
        store.question_page(QuestionQuery {
            scope: Scope::Detail,
            id: Some(q.id.clone()),
            ..Default::default()
        })
    };
    let totals = || store.question_totals(&q.id);
    measure("First detail including pending index work", 1, detail)?;
    assert_eq!(totals()?.total, votes as u64);
    assert_eq!(detail()?.items[0].answers.len(), votes.min(20));
    measure("Warm detail, up to 20 respondents", 50, detail)?;
    measure("Warm totals", 50, totals)?;
    measure("Warm browse, up to 20 questions", 50, || {
        store.question_page(Default::default())
    })?;
    sync(1, &vote)?;
    measure("Totals after one more vote", 1, totals)?;
    assert_eq!(totals()?.total, votes as u64 + 1);
    Ok(())
}
