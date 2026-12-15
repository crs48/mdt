use mdt_core::{
    Attachment, Document, Identity,
    document::{MAX_BODY, MAX_FILE, MAX_HEADER},
    proof,
    questions::{Interaction, OptionLabel, Prompt},
};
use sha2::{Digest, Sha256};
use std::{hint::black_box, time::Instant};

fn signed(header: usize, body: usize) -> Document {
    let key = Identity::from_seed([84; 32]);
    let mut doc = Document::create(&key, "Sample", "x".repeat(body), None, None).unwrap();
    if header != 0 {
        let padding = header - doc.header.len() - 2;
        doc.header.push_str(&format!("#{}\n", "x".repeat(padding)));
        doc.id = hex::encode(Sha256::digest(doc.canonical_markdown().unwrap()));
        doc.signature = proof::sign(&key, std::slice::from_ref(&doc.id))
            .unwrap()
            .remove(0);
    }
    doc
}

fn detailed_poll() -> Document {
    let key = Identity::from_seed([84; 32]);
    let poll = Interaction::Question(Prompt {
        prompt: "Pick one or more datasets".into(),
        scope: "independent".into(),
        reuse_of: None,
        v: 1,
        mode: "multiple".into(),
        options: (0..20)
            .map(|i| OptionLabel {
                id: format!("item_{i}"),
                label: format!("{i:02} {}", "x".repeat(117)),
            })
            .collect(),
    });
    let original =
        Document::create_interactive(&key, "Sample", "Pick a dataset".into(), None, poll.clone())
            .unwrap();
    let attachments = (0..32)
        .map(|i| Attachment {
            hash: hex::encode(Sha256::digest([i])),
            name: format!("{i:02}-{}.json", "x".repeat(247)),
            mime: "application/json".into(),
            size: 1,
        })
        .collect();
    Document::create_interactive_revision(
        &key,
        "Sample",
        "Pick one or more datasets".into(),
        &original,
        vec![original.id.clone()],
        attachments,
        Some(poll),
    )
    .unwrap()
}

#[test]
fn a_poll_can_use_all_choices_and_media_without_hiding_data_in_markdown() {
    let post = detailed_poll();
    assert!(post.header.len() > 16 * 1024);
    assert_eq!(post.body, "Pick one or more datasets");
    assert_eq!(
        Document::from_markdown(&post.to_markdown().unwrap()).unwrap(),
        post
    );
}

#[test]
fn exact_header_and_body_limits_are_independent_of_the_proof() {
    let doc = signed(MAX_HEADER, MAX_BODY);
    assert_eq!(doc.header.len(), 65536);
    assert_eq!(doc.body.len(), 262144);
    assert_eq!(MAX_FILE, 524288);
    let file = doc.to_markdown().unwrap();
    assert!(file.len() > 300 * 1024);
    assert_eq!(Document::from_markdown(&file).unwrap(), doc);
    let mut oversized = doc.clone();
    oversized.header.push('\n');
    assert!(oversized.canonical_markdown().is_err());
    assert!(Document::from_markdown(&file.replace("[metadata]", " [metadata]")).is_err());
    let mut large_body = doc;
    large_body.body.push('a');
    assert!(large_body.canonical_markdown().is_err());
}

#[test]
fn json_escaping_cannot_exceed_transport_budget() {
    let identity = Identity::from_seed([33; 32]);
    let error = Document::create(
        &identity,
        "Sample",
        format!("X{}", "\t".repeat(MAX_BODY - 1)),
        None,
        None,
    )
    .unwrap_err();
    assert!(error.to_string().contains("file or wire limit"));
}

#[test]
#[ignore = "Run explicitly in an optimized build to measure signed file validation"]
fn benchmark_metadata() {
    for post in [
        signed(0, 100),
        signed(16 * 1024, 100),
        detailed_poll(),
        signed(MAX_HEADER, 100),
        signed(MAX_HEADER, MAX_BODY),
    ] {
        let file = post.to_markdown().unwrap();
        let mut samples = Vec::new();
        for run in 0..110 {
            let timer = Instant::now();
            black_box(Document::from_markdown(black_box(&file)).unwrap());
            if run >= 10 {
                samples.push(timer.elapsed().as_secs_f64() * 1000.0);
            }
        }
        samples.sort_by(f64::total_cmp);
        println!(
            "header={} body={} wire={} p50_ms={:.3} p95_ms={:.3}",
            post.header.len(),
            post.body.len(),
            serde_json::to_vec(&post).unwrap().len(),
            samples[49],
            samples[94]
        );
    }
}
