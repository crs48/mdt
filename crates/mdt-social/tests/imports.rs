use mdt_core::{Document, Store};
use mdt_social::{
    archive,
    auth::callback_query,
    http::{public_ip, public_url},
    identity::{valid_did, valid_handle},
    mentions, records,
};
use serde_json::json;
use std::{collections::BTreeMap, io::Write, path::Path, sync::Arc};
use tokio_util::sync::CancellationToken;
use zip::{ZipWriter, write::SimpleFileOptions};

const DID: &str = "did:plc:abcdefghijklmnopqrstuvwx";

fn archive_fixture(path: &Path, with_media: bool, malicious: bool) {
    let mut zip = ZipWriter::new(std::fs::File::create(path).unwrap());
    let mut write = |name: &str, body: &[u8]| {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(body).unwrap();
    };
    write(
        "archive/data/account.js",
        br#"window.YTD.account.part0 = [{"account":{"accountId":"123"}}];"#,
    );
    let tweets = json!([
        {"tweet":{"id_str":"456","full_text":"A photo for @alice","created_at":"Wed Oct 10 20:19:24 +0000 2018","extended_entities":{"media":[{"type":"photo","media_url_https":"https://pbs.twimg.com/media/photo.png"}]}}},
        {"tweet":{"id_str":"457","full_text":"Second post","created_at":"2018-10-11T20:19:24Z"}},
        {"tweet":{"id_str":"458","full_text":"RT @someone: someone else's words","created_at":"2018-10-12T20:19:24Z"}}
    ]);
    let text = if malicious {
        "window.YTD.tweets.part0 = alert('must never execute')".to_owned()
    } else {
        format!("window.YTD.tweets.part0 = {tweets};")
    };
    write("archive/data/tweets.js", text.as_bytes());
    if with_media {
        write(
            "archive/data/tweet_media/456-photo.png",
            b"test image bytes",
        );
    }
    write(
        "../../not-extracted.txt",
        b"never written outside blob store",
    );
    zip.finish().unwrap();
}

#[test]
fn archive_preserves_media_dates_and_signature_without_publishing_or_duplicates() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("archive.zip");
    archive_fixture(&path, true, false);
    let store = Arc::new(Store::open(&dir.path().join("profile")).unwrap());
    let cancel = CancellationToken::new();
    let first = archive::import(store.clone(), &path, Some("123"), &cancel, |_| Ok(())).unwrap();
    assert_eq!((first.imported, first.media, first.failed), (2, 1, 0));
    let posts = store.feed(None, false, None).unwrap().posts;
    assert_eq!(posts.len(), 2);
    let photo = posts
        .iter()
        .find(|p| p.metadata.source.as_ref().unwrap().post_id == "456")
        .unwrap();
    assert_eq!(photo.metadata.created_at, 1_539_202_764);
    assert_eq!(
        photo.metadata.source.as_ref().unwrap().created_at,
        "Wed Oct 10 20:19:24 +0000 2018"
    );
    assert!(photo.body.contains("@alice"));
    assert_eq!(
        Document::from_markdown(&photo.to_markdown().unwrap()).unwrap(),
        *photo
    );
    let media = &photo.metadata.attachments[0];
    assert_eq!(
        std::fs::read(store.blobs().path(&media.hash).unwrap()).unwrap(),
        b"test image bytes"
    );
    assert!(store.public_page(0).unwrap().posts.is_empty());
    assert!(store.public_attachment(&media.hash).unwrap().is_none());
    let second = archive::import(store.clone(), &path, Some("123"), &cancel, |_| Ok(())).unwrap();
    assert_eq!((second.imported, second.duplicates), (0, 2));
    drop(store);
    assert_eq!(
        Store::open(&dir.path().join("profile"))
            .unwrap()
            .feed(None, false, None)
            .unwrap()
            .posts
            .len(),
        2
    );
}

#[test]
fn missing_archive_media_is_retryable_without_committing_an_incomplete_post() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("archive.zip");
    let store = Arc::new(Store::open(&dir.path().join("profile")).unwrap());
    archive_fixture(&path, false, false);
    let first = archive::import(
        store.clone(),
        &path,
        None,
        &CancellationToken::new(),
        |_| Ok(()),
    )
    .unwrap();
    assert_eq!((first.imported, first.failed), (1, 1));
    assert!(!store.has_source("x", "123", "456").unwrap());
    assert!(first.detail.contains("missing 456-photo.png"));
    archive_fixture(&path, true, false);
    let second = archive::import(
        store.clone(),
        &path,
        None,
        &CancellationToken::new(),
        |_| Ok(()),
    )
    .unwrap();
    assert_eq!(
        (second.imported, second.duplicates, second.failed),
        (1, 1, 0)
    );
    assert_eq!(store.feed(None, false, None).unwrap().posts.len(), 2);
}

#[test]
fn archive_rejects_account_mismatch_and_executable_data_and_can_pause() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("archive.zip");
    let store = Arc::new(Store::open(&dir.path().join("profile")).unwrap());
    archive_fixture(&path, true, false);
    assert!(
        archive::import(
            store.clone(),
            &path,
            Some("999"),
            &CancellationToken::new(),
            |_| Ok(())
        )
        .is_err()
    );
    let cancel = CancellationToken::new();
    cancel.cancel();
    assert_eq!(
        archive::import(store.clone(), &path, None, &cancel, |_| Ok(()))
            .unwrap()
            .status,
        "paused"
    );
    archive_fixture(&path, true, true);
    assert!(
        archive::import(
            store.clone(),
            &path,
            None,
            &CancellationToken::new(),
            |_| Ok(())
        )
        .is_err()
    );
    assert!(store.feed(None, false, None).unwrap().posts.is_empty());
}

#[test]
fn bluesky_facets_use_utf8_byte_offsets_and_stable_dids() {
    let text = "🦋 Hi @alice.bsky.social and @twitter";
    let start = text.find('@').unwrap();
    let end = start + "@alice.bsky.social".len();
    let record = json!({"uri":format!("at://{DID}/app.bsky.feed.post/abc"), "value":{
        "text":text,"createdAt":"2025-01-01T00:00:00Z",
        "facets":[
            {"index":{"byteStart":start,"byteEnd":end},"features":[{"$type":"app.bsky.richtext.facet#mention","did":DID}]},
            {"index":{"byteStart":1,"byteEnd":3},"features":[{"$type":"app.bsky.richtext.facet#mention","did":DID}]}
        ], "embed":{"$type":"app.bsky.embed.external","external":{"title":"Example","uri":"https://example.com/page#section"}}
    }});
    let normalized = records::bluesky(&record, DID, "https://example.com").unwrap();
    assert!(
        normalized
            .body
            .contains(&format!("https://bsky.app/profile/{DID}"))
    );
    assert!(normalized.body.contains("@twitter"));
    assert!(normalized.body.contains("page#section"));
    assert!(normalized.body.starts_with("🦋 Hi "));
    assert!(
        records::bluesky(
            &record,
            "did:plc:zyxwvutsrqponmlkjihgfedcb",
            "https://example.com"
        )
        .is_err()
    );
}

#[test]
fn x_preserves_long_posts_and_quotes_and_requires_all_media() {
    let tweet = json!({"id":"456","author_id":"123","text":"truncated","note_tweet":{"text":"Long post @alice","entities":{}},"created_at":"2025-01-01T00:00:00Z","attachments":{"media_keys":["video"]},"referenced_tweets":[{"type":"quoted","id":"999"}]});
    assert!(records::x(&tweet, "123", &json!({}), false).is_err());
    let includes = json!({"media":[{"media_key":"video","type":"video","variants":[{"content_type":"video/mp4","bit_rate":100,"url":"https://video.twimg.com/small.mp4"},{"content_type":"video/mp4","bit_rate":200,"url":"https://video.twimg.com/large.mp4"}]}]});
    let record = records::x(&tweet, "123", &includes, false).unwrap();
    assert!(record.body.starts_with("Long post [@alice](mdt://alias/x/"));
    assert!(!record.body.contains("bsky.app"));
    assert!(record.body.contains("https://x.com/i/status/999"));
    assert!(record.media[0].url.ends_with("large.mp4"));
    assert!(records::x(&tweet, "999", &includes, false).is_err());
}

#[test]
fn mentions_only_resolve_full_handles_in_markdown_prose() {
    let body = "Hi @alice.bsky.social. @twitter alice@example.com `@code.bsky.social`\n\n```md\n@fenced.bsky.social\n```\n\n[An @linked.bsky.social](https://example.com) ![@image.bsky.social](image.png)\n\n\\@escaped.bsky.social @invalid.bsky.social_extra @bob.example.com";
    let handles: Vec<_> = mentions::candidates(body)
        .into_iter()
        .map(|(_, h)| h)
        .collect();
    assert_eq!(handles, ["alice.bsky.social", "bob.example.com"]);
    let resolved = mentions::render(
        body,
        &BTreeMap::from([
            ("alice.bsky.social".into(), Some(DID.into())),
            ("bob.example.com".into(), None),
        ]),
    );
    assert!(resolved.body.starts_with(&format!(
        "Hi [@alice.bsky.social](https://bsky.app/profile/{DID}). @twitter"
    )));
    assert_eq!(resolved.unresolved, ["bob.example.com"]);
    assert_eq!(mentions::candidates(&resolved.body).len(), 1);
}

#[test]
fn oauth_callback_rejects_state_confusion_and_duplicate_parameters() {
    assert_eq!(
        callback_query("/oauth/callback?state=expected&code=abc", "expected").unwrap()["code"],
        "abc"
    );
    for target in [
        "/oauth/callback?state=wrong&code=abc",
        "/oauth/callback?code=abc",
        "/oauth/callback?state=expected&state=other",
        "/oauth/callback?state=expected&code=abc&code=other",
        "//evil.example/oauth/callback?state=expected",
        "/oauth/callback?state=expected#fragment",
    ] {
        assert!(callback_query(target, "expected").is_err(), "{target}");
    }
}

#[test]
fn discovery_rejects_private_destinations_and_malformed_identities() {
    for value in [
        "http://example.com",
        "https://user:password@example.com",
        "https://127.0.0.1",
        "https://[::1]",
        "https://192.168.1.1",
        "https://10.1.1.1",
        "https://100.64.0.1",
        "https://host.local",
        "https://169.254.169.254",
    ] {
        assert!(public_url(value).is_err(), "{value}");
    }
    for value in [
        "::ffff:127.0.0.1",
        "2002:7f00:1::",
        "198.18.0.1",
        "0.0.0.0",
        "2001:db8::1",
    ] {
        assert!(!public_ip(value.parse().unwrap()), "{value}");
    }
    assert!(public_url("https://bsky.social").is_ok());
    assert!(valid_handle("alice.bsky.social"));
    assert!(!valid_handle("twitter_user"));
    assert!(!valid_handle("alice..social"));
    assert!(!valid_handle("example.123"));
    assert!(valid_did(DID));
    assert!(!valid_did("did:plc:"));
    assert!(!valid_did("did:web:"));
}
