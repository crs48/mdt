use mdt_core::{Attachment, Document, Identity};
use mdt_social::posting::{preview, record_key};

#[test]
fn markdown_links_and_mentions_use_utf8_facets_and_canonical_dids() {
    let did = "did:plc:abcdefghijklmnopqrstuvwx";
    let markdown = format!(
        "**Hi 👋** [@alice.test](https://bsky.app/profile/{did}) and [docs](https://mdt.sh)"
    );
    let bsky = preview(&markdown, &[], "bluesky").unwrap();
    assert_eq!(bsky.text, "Hi 👋 @alice.test and docs");
    assert_eq!(bsky.facets[0]["features"][0]["did"], did);
    let start = bsky.facets[0]["index"]["byteStart"].as_u64().unwrap() as usize;
    let end = bsky.facets[0]["index"]["byteEnd"].as_u64().unwrap() as usize;
    assert_eq!(&bsky.text[start..end], "@alice.test");
    let x = preview(&markdown, &[], "x").unwrap();
    assert!(!x.text.contains("@alice"));
    assert!(x.text.contains(&format!("https://bsky.app/profile/{did}")));
}

#[test]
fn limits_never_silently_drop_files_or_truncate_posts() {
    let attachment = Attachment {
        hash: "a".repeat(64),
        name: "report.pdf".into(),
        mime: "application/pdf".into(),
        size: 5,
    };
    let bsky = preview(&"👨‍👩‍👧‍👦".repeat(301), &[attachment], "bluesky").unwrap();
    assert_eq!(bsky.count, 301);
    assert_eq!(bsky.issues.len(), 2);
    assert_eq!(bsky.attachments.len(), 1);
    assert_eq!(preview(&"a".repeat(281), &[], "x").unwrap().issues.len(), 1);
}

#[test]
fn retries_use_a_stable_valid_tid_without_overwriting_other_posts() {
    let identity = Identity::generate();
    let a = Document::create(&identity, "A", "Hello".into(), None, None).unwrap();
    let b = Document::create(&identity, "A", "Hello".into(), None, None).unwrap();
    let key = record_key(&a);
    assert_eq!(key, record_key(&a));
    assert_eq!(key.len(), 13);
    assert!(
        key.bytes()
            .all(|b| b"234567abcdefghijklmnopqrstuvwxyz".contains(&b))
    );
    assert_ne!(key, record_key(&b));
}
