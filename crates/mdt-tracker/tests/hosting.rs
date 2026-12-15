#![cfg(feature = "server")]
use mdt_core::{Document, Identity, Store};
use mdt_tracker::{
    archive::Archive,
    backend::Backend,
    config::Config,
    protocol::PublicPost,
    server::{Server, router},
};

async fn serve(state: &std::sync::Arc<Server>) -> (String, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let app = router(state.clone(), state.config.data.join("web"));
    (
        origin,
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() }),
    )
}

async fn publish(origin: &str, key: &Identity, post: &Document) -> reqwest::StatusCode {
    reqwest::Client::new()
        .post(format!("{origin}/v1/posts"))
        .json(&PublicPost::create(key, post.clone()).unwrap())
        .send()
        .await
        .unwrap()
        .status()
}

async fn race_last_slot(origins: [&str; 2], archive: &Archive) -> (Identity, Document) {
    let key = Identity::generate();
    let [a, b] =
        ["First", "Other"].map(|s| Document::create(&key, "Test", s.into(), None, None).unwrap());
    let (left, right) = tokio::join!(publish(origins[0], &key, &a), publish(origins[1], &key, &b));
    let (winner, loser) = match (left.as_u16(), right.as_u16()) {
        (200, 429) => (a, b),
        (429, 200) => (b, a),
        statuses => panic!("Expected one successful admission, got {statuses:?}"),
    };
    assert!(archive.receipt(&loser.id).await.is_err());
    assert_eq!(
        archive.receipt(&winner.id).await.unwrap().publication.post,
        winner
    );
    assert_eq!(publish(origins[1], &key, &winner).await, 200);
    (key, loser)
}

async fn conflicting_manifests(origins: [&str; 2]) -> String {
    use sha2::{Digest, Sha256};
    let http = reqwest::Client::new();
    let video = b"\0\0\0\x18ftypisom\0\0\0\0isommp42\0\0\0\x08free";
    let text = b"<!doctype html><html><body>Download only</body></html>";
    let claim = |bytes: &[u8], mime: &str| mdt_core::Attachment {
        hash: hex::encode(Sha256::digest(bytes)),
        size: bytes.len() as u64,
        name: "fixture".into(),
        mime: mime.into(),
    };
    let correct = claim(video, "video/mp4");
    let wrong_type = claim(video, "image/png");
    let mut wrong_size = correct.clone();
    wrong_size.size += 1;
    let disguised = claim(text, "image/jpeg");
    let make = |key: &Identity, attachments| {
        Document::create_with_attachments(key, "Fixture", "Media".into(), None, None, attachments)
            .unwrap()
    };
    let early = Identity::generate();
    let author = Identity::generate();
    let early_post = make(&early, vec![wrong_size, disguised.clone()]);
    let mislabeled = make(&early, vec![wrong_type]);
    let valid = make(&author, vec![correct.clone()]);
    let video_url = format!("{}/v1/media/{}", origins[0], correct.hash);
    let read_url = format!("{}/v1/media/{}", origins[1], correct.hash);
    let text_url = format!("{}/v1/media/{}", origins[1], disguised.hash);
    assert_eq!(publish(origins[0], &early, &early_post).await, 200);
    // A larger size claim alone cannot authorize the actual bytes.
    assert!(
        !http
            .put(&video_url)
            .body(video.as_slice())
            .send()
            .await
            .unwrap()
            .status()
            .is_success()
    );
    assert_eq!(
        http.put(&text_url)
            .body(text.as_slice())
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    let response = http.get(&text_url).send().await.unwrap();
    assert_eq!(
        response.headers()["content-type"],
        "application/octet-stream"
    );
    assert_eq!(response.headers()["content-disposition"], "attachment");
    assert_eq!(response.headers()["x-content-type-options"], "nosniff");
    assert_eq!(publish(origins[1], &early, &mislabeled).await, 200);
    assert_eq!(publish(origins[1], &author, &valid).await, 200);
    assert_eq!(
        http.put(&video_url)
            .body(video.as_slice())
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    let response = http.get(&read_url).send().await.unwrap();
    assert_eq!(response.headers()["content-type"], "video/mp4");
    assert_eq!(response.headers()["content-disposition"], "inline");
    assert_eq!(response.bytes().await.unwrap().as_ref(), video);
    // Removing the matching MIME claim must also remove inline permission.
    let withdraw = |key: &Identity, id: &str| {
        Document::create_withdrawal(key, "Fixture", id, String::new()).unwrap()
    };
    assert_eq!(
        publish(origins[0], &author, &withdraw(&author, &valid.id)).await,
        200
    );
    let response = http.get(&read_url).send().await.unwrap();
    assert_eq!(
        response.headers()["content-type"],
        "application/octet-stream"
    );
    assert_eq!(response.headers()["content-disposition"], "attachment");
    assert_eq!(
        publish(origins[1], &early, &withdraw(&early, &mislabeled.id)).await,
        200
    );
    assert_eq!(http.get(&read_url).send().await.unwrap().status(), 404);
    disguised.hash
}

#[tokio::test]
async fn media_reads_require_matching_live_claims_and_verified_archive_bytes() {
    let root = tempfile::tempdir().unwrap();
    let state = Server::open(root.path()).unwrap();
    let (origin, task) = serve(&state).await;
    let hash = conflicting_manifests([&origin, &origin]).await;
    let path = root.path().join("archive/media").join(&hash);
    let len = std::fs::metadata(&path).unwrap().len() as usize;
    std::fs::write(path, vec![0; len]).unwrap();
    let response = reqwest::get(format!("{origin}/v1/media/{hash}"))
        .await
        .unwrap();
    assert!(!response.status().is_success());
    task.abort();
}

#[tokio::test]
async fn full_cache_reserves_one_withdrawal_per_author_root_and_replays() {
    let root = tempfile::tempdir().unwrap();
    let archive = Archive::local(&root.path().join("archive")).unwrap();
    let mut config = Config::at(&root.path().join("tracker"));
    config.limits.documents = 1;
    let state = Server::configured(config.clone(), None, archive.clone()).unwrap();
    let (origin, task) = serve(&state).await;
    let (key, loser) = race_last_slot([&origin, &origin], &archive).await;
    assert!(
        !root
            .path()
            .join("archive")
            .join(Archive::document_key(&loser))
            .exists()
    );
    let winner = state
        .registry
        .search(Default::default())
        .unwrap()
        .posts
        .pop()
        .unwrap();
    let stranger = Identity::generate();
    let fake = Document::create_withdrawal(&stranger, "Other", &winner.id, String::new()).unwrap();
    let unknown = Document::create_withdrawal(&key, "Test", &loser.id, String::new()).unwrap();
    let withdrawal =
        Document::create_withdrawal(&key, "Test", &winner.id, "Withdraw".into()).unwrap();
    let extra = Document::create_withdrawal(&key, "Test", &winner.id, "Again".into()).unwrap();
    assert_eq!(publish(&origin, &stranger, &fake).await, 429);
    assert_eq!(publish(&origin, &key, &unknown).await, 429);
    assert_eq!(publish(&origin, &key, &withdrawal).await, 200);
    assert_eq!(publish(&origin, &key, &withdrawal).await, 200);
    assert_eq!(publish(&origin, &key, &extra).await, 429);
    assert!(state.registry.document(&winner.id).is_err());
    task.abort();
    config.data = root.path().join("restored");
    let restored = Server::configured(config, None, archive).unwrap();
    assert_eq!(restored.replay().await.unwrap(), 2);
    assert!(restored.registry.document(&winner.id).is_err());
    assert!(restored.registry.document(&withdrawal.id).is_ok());
    assert!(restored.registry.cache_document(&loser).is_err());
}

#[tokio::test]
async fn archive_failure_leaves_an_invisible_reservation_until_retry_or_replay() {
    let root = tempfile::tempdir().unwrap();
    let archive = Archive::local(&root.path().join("archive")).unwrap();
    let key = Identity::generate();
    let [post, other] =
        ["First", "Other"].map(|s| Document::create(&key, "Test", s.into(), None, None).unwrap());
    let mut config = Config::at(&root.path().join("tracker"));
    config.limits.documents = 1;
    let state = Server::configured(config, None, archive.clone()).unwrap();
    let (origin, task) = serve(&state).await;
    let blocker = root.path().join("archive/receipts");
    std::fs::write(&blocker, "unavailable").unwrap();
    let response = reqwest::Client::new()
        .post(format!("{origin}/v1/posts"))
        .json(&PublicPost::create(&key, post.clone()).unwrap())
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 503);
    assert_eq!(
        response.json::<serde_json::Value>().await.unwrap(),
        serde_json::json!({"error":{"message":"Service Unavailable"}})
    );
    assert!(state.registry.document(&post.id).is_err());
    assert_eq!(publish(&origin, &key, &other).await, 429);
    assert!(
        state
            .startup()
            .await
            .unwrap_err()
            .to_string()
            .contains("replay")
    );
    std::fs::remove_file(blocker).unwrap();
    assert_eq!(state.replay().await.unwrap(), 0);
    state.startup().await.unwrap();
    assert_eq!(publish(&origin, &key, &other).await, 200);
    assert!(archive.receipt(&post.id).await.is_err());
    task.abort();
}

#[tokio::test]
async fn byte_limit_precedes_durable_acceptance_and_survives_replay() {
    let root = tempfile::tempdir().unwrap();
    let archive = Archive::local(&root.path().join("archive")).unwrap();
    let key = Identity::generate();
    let post = Document::create(&key, "Test", "At quota".into(), None, None).unwrap();
    let large = Document::create(&key, "Test", "Over quota".repeat(100), None, None).unwrap();
    let withdrawal =
        Document::create_withdrawal(&key, "Test", &post.id, "Withdraw".into()).unwrap();
    let mut config = Config::at(&root.path().join("tracker"));
    config.limits.document_bytes = serde_json::to_vec(&post).unwrap().len() as i64;
    let state = Server::configured(config.clone(), None, archive.clone()).unwrap();
    let (origin, task) = serve(&state).await;
    assert_eq!(publish(&origin, &key, &large).await, 429);
    assert!(!archive.has_receipts().await.unwrap());
    assert!(!root.path().join("archive/records").exists());
    assert_eq!(publish(&origin, &key, &post).await, 200);
    assert_eq!(publish(&origin, &key, &withdrawal).await, 200);
    task.abort();
    config.data = root.path().join("restored");
    let restored = Server::configured(config.clone(), None, archive.clone()).unwrap();
    assert_eq!(restored.replay().await.unwrap(), 2);
    config.limits.document_bytes -= 1;
    config.data = root.path().join("small");
    let too_small = Server::configured(config, None, archive).unwrap();
    assert!(too_small.replay().await.is_err());
    assert!(
        too_small
            .registry
            .search(Default::default())
            .unwrap()
            .posts
            .is_empty()
    );
    assert!(too_small.registry.document_count().unwrap() <= 1);
    assert!(too_small.startup().await.is_err());
}

#[tokio::test]
async fn compact_receipts_preserve_cache_authorization() -> anyhow::Result<()> {
    use std::fs;
    let root = tempfile::tempdir()?;
    let archive = Archive::local(root.path())?;
    let key = Identity::generate();
    let first = Document::create(&key, "Test", "Original content".into(), None, None)?;
    let second = Document::create(&key, "Test", "Another post".into(), None, None)?;
    let mut publication = PublicPost::create(&key, first.clone())?;
    archive.accept(publication.clone()).await?;
    let receipt = root.path().join(format!("receipts/{}.json", first.id));
    let original_receipt = fs::read(&receipt)?;
    let record = root.path().join(Archive::document_key(&first));
    assert_eq!(fs::read_to_string(&record)?, first.canonical_markdown()?);
    assert_eq!(archive.receipt(&first.id).await?.publication.post, first);

    let [a, b]: [String; 2] = mdt_core::proof::sign(&key, &[first.id.clone(), second.id.clone()])?
        .try_into()
        .unwrap();
    publication.post.signature = a;
    // The original authorization signs the stable content ID, not the evidence.
    archive.accept(publication.clone()).await?;
    let mut sibling = PublicPost::create(&key, second)?;
    sibling.post.signature = b;
    archive.accept(sibling.clone()).await?;
    let compact = fs::read(&receipt)?;
    assert!(compact.len() < 1024 && compact.len() * 4 < original_receipt.len());
    assert_eq!(fs::read_to_string(&record)?, first.canonical_markdown()?);
    let certs = root.path().join("certificates");
    assert_eq!(fs::read_dir(&certs)?.count(), 1);
    let restored = archive.receipt(&first.id).await?.publication;
    assert_eq!(restored.signature, publication.signature);
    assert_eq!(restored.post, publication.post);
    assert_eq!(
        archive.receipt(&sibling.post.id).await?.publication.post,
        sibling.post
    );

    // A reader that got the old receipt before replacement still has valid content.
    fs::write(&receipt, &original_receipt)?;
    assert_eq!(archive.receipt(&first.id).await?.publication.post, first);
    for (field, value) in [
        ("accepted_at", serde_json::json!(1)),
        ("accepted_at", serde_json::json!(u64::MAX)),
        (
            "published_at",
            serde_json::json!(publication.published_at - 1),
        ),
        ("authorization", serde_json::json!(sibling.signature)),
        ("root", serde_json::json!("../invalid")),
    ] {
        let mut bad: serde_json::Value = serde_json::from_slice(&compact)?;
        bad[field] = value;
        fs::write(&receipt, serde_json::to_vec(&bad)?)?;
        assert!(
            archive.receipt(&first.id).await.is_err(),
            "Accepted invalid {field}"
        );
    }
    let mut bad: serde_json::Value = serde_json::from_slice(&compact)?;
    bad["evidence"]["batch"]["path"] = serde_json::json!("wrong");
    fs::write(&receipt, serde_json::to_vec(&bad)?)?;
    assert!(archive.receipt(&first.id).await.is_err());
    fs::write(&receipt, compact)?;
    let certificate = certs.join(mdt_core::proof::position(&publication.post.signature)?.0);
    let mut bytes = fs::read(&certificate)?;
    bytes[0] ^= 1;
    fs::write(&certificate, bytes)?;
    assert!(archive.receipt(&first.id).await.is_err());
    assert!(archive.receipt(&sibling.post.id).await.is_err());
    Ok(())
}

#[tokio::test]
async fn archive_rebuild_verifies_publication_and_keeps_withdrawals_suppressed() {
    let root = tempfile::tempdir().unwrap();
    let profile = Store::open(&root.path().join("profile")).unwrap();
    let post = profile
        .publish("Portable public history".into(), None)
        .unwrap();
    let revision = profile
        .revise(
            vec![post.id.clone()],
            "Revised public history".into(),
            vec![],
            None,
        )
        .unwrap();
    let (withdrawal, _) = profile.withdraw(&post.id, "Withdrawn".into()).unwrap();
    let state = Server::open(&root.path().join("tracker")).unwrap();
    for record in [&revision, &withdrawal, &post] {
        state
            .archive
            .accept(PublicPost::create(profile.identity(), record.clone()).unwrap())
            .await
            .unwrap();
    }
    // A fresh projection must not serve partial history before withdrawals replay.
    assert!(
        state
            .startup()
            .await
            .unwrap_err()
            .to_string()
            .contains("replay")
    );
    assert_eq!(state.replay().await.unwrap(), 3);
    assert!(state.registry.document(&post.id).is_err());
    assert!(state.registry.document(&revision.id).is_err());
    assert!(
        state
            .registry
            .search(Default::default())
            .unwrap()
            .posts
            .is_empty()
    );
    assert_eq!(state.registry.document(&withdrawal.id).unwrap(), withdrawal);
    assert_eq!(state.replay().await.unwrap(), 3); // idempotent
    state.startup().await.unwrap();
    let receipt = state.archive.receipt(&post.id).await.unwrap();
    assert_eq!(receipt.publication.post, post);
    let file = state
        .config
        .data
        .join("archive")
        .join(Archive::document_key(&post));
    std::fs::write(file, "corrupt retained file").unwrap();
    assert!(state.replay().await.is_err());
    assert!(state.config.data.join("recovering").exists());
    assert!(state.startup().await.is_err());
}

#[tokio::test]
async fn unsigned_archive_records_do_not_authorize_publication() {
    let root = tempfile::tempdir().unwrap();
    let archive = Archive::local(root.path()).unwrap();
    let identity = Identity::generate();
    let post = Document::create(&identity, "Test", "Private".into(), None, None).unwrap();
    assert!(
        archive
            .accept(PublicPost {
                post: post.clone(),
                published_at: mdt_core::now(),
                signature: "0".repeat(128)
            })
            .await
            .is_err()
    );
    assert!(!archive.has_receipts().await.unwrap());
    let orphan = root.path().join(Archive::document_key(&post));
    std::fs::create_dir_all(orphan.parent().unwrap()).unwrap();
    std::fs::write(orphan, post.canonical_markdown().unwrap()).unwrap();
    assert!(!archive.has_receipts().await.unwrap());
}

#[test]
fn configuration_rejects_unknown_options_and_unbounded_queues() {
    assert!(toml::from_str::<Config>("unknown_quota = 1").is_err());
    let mut config = Config {
        content: false,
        ..Default::default()
    };
    assert!(config.validate().is_err());
    config.media = false;
    config.validate().unwrap();
    config.limits.s3_media_bytes = 0;
    assert!(config.validate().is_err());
    config.limits.s3_media_bytes = 1;
    config.database_pool = 0;
    assert!(config.validate().is_err());
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "requires disposable PostgreSQL and S3; run scripts/check-hosting.sh"]
async fn shared_replicas_use_the_same_archive_index_and_withdrawal_gate() {
    use r2d2_postgres::postgres::{Client, NoTls};
    use tokio::time::{Duration, sleep, timeout};
    let url = std::env::var("MDT_TEST_DATABASE_URL").expect("test database URL");
    let pg: r2d2_postgres::postgres::Config = url.parse().unwrap();
    assert_eq!(
        pg.get_dbname(),
        Some("mdt_hosting_test"),
        "Only the disposable test database may be reset"
    );
    let reset = url.clone();
    tokio::task::spawn_blocking(move || {
        Client::connect(&reset, NoTls)
            .unwrap()
            .batch_execute("DROP SCHEMA public CASCADE; CREATE SCHEMA public;")
            .unwrap()
    })
    .await
    .unwrap();
    let root = tempfile::tempdir().unwrap();
    let archive = Archive::from_env(root.path()).unwrap();
    assert!(archive.is_remote(), "Requires S3 test archive");
    // Compose may report a running container before its S3 bucket accepts requests.
    // Wait for an authenticated LIST. Keep each publication attempt single-shot.
    timeout(Duration::from_secs(30), async {
        while let Err(error) = archive.ready().await {
            eprintln!("Waiting for the test archive: {error}");
            sleep(Duration::from_millis(500)).await;
        }
    })
    .await
    .expect("Test archive did not become ready within 30 seconds");
    let mut servers = Vec::new();
    for name in ["a", "b"] {
        let mut config = Config::at(&root.path().join(name));
        config.limits.documents = 7;
        config.limits.s3_media_bytes = 512;
        let url = url.clone();
        let archive = archive.clone();
        servers.push(
            tokio::task::spawn_blocking(move || {
                Server::configured(config, Some(&url), archive).unwrap()
            })
            .await
            .unwrap(),
        );
    }
    let mut urls = Vec::new();
    let mut tasks = Vec::new();
    for state in &servers {
        state.startup().await.unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        urls.push(format!("http://{}", listener.local_addr().unwrap()));
        let app = router(state.clone(), root.path().join("web"));
        tasks.push(tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap()
        }));
    }
    let http = reqwest::Client::new();
    let store = Store::open(&root.path().join("profile")).unwrap();
    let circle = store.save_circle(None, "engineers").unwrap();
    let sender = mdt_tracker::client::Client::new(&urls[0]).unwrap();
    let receiver = mdt_tracker::client::Client::new(&urls[1]).unwrap();
    let initial = store.pending_circle_mail().unwrap().pop().unwrap();
    sender.put_mail(&initial).await.unwrap();
    store
        .save_circle(Some(&circle.id), "engineers-west")
        .unwrap();
    let current = store.pending_circle_mail().unwrap().pop().unwrap();
    sender.put_mail(&current).await.unwrap();
    receiver.put_mail(&initial).await.unwrap();
    let read = mdt_core::circle_mail::ReadInbox::new(store.identity(), 0).unwrap();
    let page = receiver.read_mail(&read).await.unwrap();
    assert_eq!(page.len(), 1);
    assert_eq!(page[0].envelope.ciphertext, current.ciphertext);
    let media_path = root.path().join("fixture.txt");
    std::fs::write(&media_path, "Portable shared media").unwrap();
    let media = store.blobs().import(&media_path).unwrap();
    let [left, right] = [1, 2].map(|byte| {
        store
            .blobs()
            .import_bytes("capacity.txt", &[byte; 400])
            .unwrap()
    });
    let post = store
        .publish_with_attachments(
            "Indexed shared phrase".into(),
            None,
            vec![media.clone(), left.clone(), right.clone()],
        )
        .unwrap();
    let revision = store
        .revise(
            vec![post.id.clone()],
            "Indexed revised phrase".into(),
            vec![media.clone()],
            None,
        )
        .unwrap();
    // Out-of-order arrival on different replicas converges.
    for (index, record) in [(0, &revision), (1, &post)] {
        let result = http
            .post(format!("{}/v1/posts", urls[index]))
            .json(&PublicPost::create(store.identity(), record.clone()).unwrap())
            .send()
            .await
            .unwrap();
        assert_eq!(result.status(), 200, "{}", result.text().await.unwrap());
    }
    let page: mdt_tracker::protocol::SearchPage = http
        .post(format!("{}/v1/search", urls[0]))
        .json(&mdt_core::catalog::Query {
            text: "revised phrase".into(),
            ..Default::default()
        })
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(page.posts, vec![revision.clone()]);
    // Concurrent delivery of one digest consumes a single charge.
    let upload_same = |index: usize| {
        http.put(format!("{}/v1/media/{}", urls[index], media.hash))
            .body("Portable shared media")
            .send()
    };
    let (first, duplicate) = tokio::join!(upload_same(0), upload_same(1));
    for response in [first.unwrap(), duplicate.unwrap()] {
        assert_eq!(response.status(), 200, "{}", response.text().await.unwrap());
    }
    let response = http
        .get(format!("{}/v1/media/{}", urls[1], media.hash))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(response.text().await.unwrap(), "Portable shared media");
    let stranger = Identity::generate();
    let unrelated = Document::create_withdrawal(
        &stranger,
        "Stranger",
        &post.id,
        "Cannot withdraw somebody else's post".into(),
    )
    .unwrap();
    assert_eq!(
        http.post(format!("{}/v1/posts", urls[0]))
            .json(&PublicPost::create(&stranger, unrelated).unwrap())
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    assert_eq!(
        http.get(format!("{}/v1/posts/{}", urls[1], post.id))
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    conflicting_manifests([&urls[0], &urls[1]]).await;
    // Two distinct 400-byte objects fit individually, but only one may be
    // stored across both replicas. A bad digest cannot spend the last slot.
    let upload = |replica: usize, hash: &str, byte: u8| {
        http.put(format!("{}/v1/media/{hash}", urls[replica]))
            .body(vec![byte; 400])
            .send()
    };
    assert_eq!(upload(0, &left.hash, 0).await.unwrap().status(), 400);
    let (a, b) = tokio::join!(upload(0, &left.hash, 1), upload(1, &right.hash, 2));
    let (winner, value, loser) = match (a.unwrap().status().as_u16(), b.unwrap().status().as_u16())
    {
        (200, 429) => (&left, 1, &right),
        (429, 200) => (&right, 2, &left),
        pair => panic!("Expected one successful media admission, got {pair:?}"),
    };
    assert_eq!(upload(0, &winner.hash, value).await.unwrap().status(), 200);
    assert_eq!(
        http.get(format!("{}/v1/media/{}", urls[1], loser.hash))
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
    let charged = |base: &str| {
        let url = format!("{base}/metrics");
        async move {
            let metrics = reqwest::get(url).await.unwrap().text().await.unwrap();
            metrics
                .lines()
                .find_map(|line| line.strip_prefix("mdt_s3_media_charged_bytes "))
                .unwrap()
                .parse::<i64>()
                .unwrap()
        }
    };
    let used = charged(&urls[0]).await;
    assert!((400..=512).contains(&used));
    assert_eq!(charged(&urls[1]).await, used);
    race_last_slot([&urls[0], &urls[1]], &archive).await;
    let (withdrawal, _) = store.withdraw(&post.id, String::new()).unwrap();
    assert_eq!(
        http.post(format!("{}/v1/posts", urls[1]))
            .json(&PublicPost::create(store.identity(), withdrawal.clone()).unwrap())
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    for url in &urls {
        for path in [
            format!("posts/{}", post.id),
            format!("posts/{}", revision.id),
            format!("media/{}", media.hash),
        ] {
            assert_eq!(
                http.get(format!("{url}/v1/{path}"))
                    .send()
                    .await
                    .unwrap()
                    .status(),
                404
            );
        }
        assert_eq!(
            http.get(format!("{url}/ready"))
                .send()
                .await
                .unwrap()
                .status(),
            200
        );
    }
    let replicas = servers.clone();
    tokio::task::spawn_blocking(move || {
        // Presence is also shared, independently of retained content.
        let identity = Identity::generate();
        let info = mdt_net::PeerInfo {
            address: iroh::EndpointAddr::new(iroh::SecretKey::from_bytes(&[23; 32]).public()),
            author: identity.public_key(),
            name: "Hosted peer".into(),
            epoch: "0".repeat(32),
        };
        let now = mdt_core::now();
        let presence = mdt_tracker::protocol::Announcement::create(
            &identity,
            mdt_net::encode_ticket(&identity, info).unwrap(),
            vec!["f".repeat(64)],
            now,
        )
        .unwrap();
        replicas[0].registry.announce(&presence, now).unwrap();
        assert_eq!(
            replicas[1]
                .registry
                .providers(&"f".repeat(64), now)
                .unwrap()
                .len(),
            1
        );
        assert!(
            replicas[1]
                .registry
                .providers(&"f".repeat(64), now + 901)
                .unwrap()
                .is_empty()
        );
        // Exhaust one shared budget by alternating replicas; it must not multiply.
        let mut accepted = 0;
        for index in 0..150 {
            if let Backend::Postgres(db) = &replicas[index % 2].registry
                && db.write_budget().is_ok()
            {
                accepted += 1;
            }
        }
        assert!(accepted <= 120); // never a separate 120-write allowance per replica
        for replica in &replicas {
            if let Backend::Postgres(db) = &replica.registry {
                assert!(db.write_budget().is_err());
            }
        }
    })
    .await
    .unwrap();
    // A shared maintenance latch fails readiness and public requests on every replica.
    let state = servers[0].clone();
    tokio::task::spawn_blocking(move || {
        if let Backend::Postgres(db) = &state.registry {
            db.set_ready(false).unwrap();
        }
    })
    .await
    .unwrap();
    assert_eq!(
        http.get(format!("{}/ready", urls[1]))
            .send()
            .await
            .unwrap()
            .status(),
        503
    );
    assert_eq!(
        http.get(format!("{}/v1/posts/{}", urls[1], withdrawal.id))
            .send()
            .await
            .unwrap()
            .status(),
        503
    );
    for task in tasks {
        task.abort();
        let _ = task.await;
    }
    for state in &servers {
        state.tasks.close();
        state.tasks.wait().await;
    }
    drop(servers);
    // Delete only this fixture's projection; retained private archive is sufficient.
    let reset = url.clone();
    tokio::task::spawn_blocking(move || {
        Client::connect(&reset, NoTls)
            .unwrap()
            .batch_execute("DROP SCHEMA public CASCADE; CREATE SCHEMA public;")
            .unwrap()
    })
    .await
    .unwrap();
    let mut config = Config::at(&root.path().join("restored"));
    config.limits.documents = 7;
    let restored = tokio::task::spawn_blocking(move || {
        Server::configured(config, Some(&url), archive).unwrap()
    })
    .await
    .unwrap();
    assert!(restored.startup().await.is_err());
    assert_eq!(restored.replay().await.unwrap(), 10);
    restored.startup().await.unwrap();
    let (recovered, task) = serve(&restored).await;
    assert_eq!(charged(&recovered).await, used);
    task.abort();
    let post_id = post.id;
    let revision_id = revision.id;
    let withdrawal_id = withdrawal.id;
    tokio::task::spawn_blocking(move || {
        assert!(restored.registry.document(&post_id).is_err());
        assert!(restored.registry.document(&revision_id).is_err());
        assert!(restored.registry.document(&withdrawal_id).is_ok());
    })
    .await
    .unwrap();
}

#[test]
fn a_local_tracker_directory_has_one_writer() {
    let root = tempfile::tempdir().unwrap();
    let first = Server::open(root.path()).unwrap();
    assert!(Server::open(root.path()).is_err());
    drop(first);
    assert!(Server::open(root.path()).is_ok());
}

#[tokio::test]
async fn encrypted_rosters_and_device_requests_have_separate_authority() {
    use mdt_core::circle_mail::{ReadInbox, inbox};
    use mdt_tracker::client::Client;

    async fn upload(store: &Store, client: &Client) {
        for mail in store.pending_circle_mail().unwrap() {
            client.put_mail(&mail).await.unwrap();
            client.put_mail(&mail).await.unwrap(); // retry after a lost acknowledgement
            store.sent_circle_mail(&mail).unwrap();
        }
    }
    async fn download(store: &Store, client: &Client) {
        let cursor = store
            .setting("inbox-cursor")
            .unwrap()
            .map(|v| v.parse().unwrap())
            .unwrap_or(0);
        let read = ReadInbox::new(store.identity(), cursor).unwrap();
        for item in client.read_mail(&read).await.unwrap() {
            store.receive_circle_mail(&item, "inbox-cursor").unwrap();
        }
    }
    let tmp = tempfile::tempdir().unwrap();
    let profile = |name: &str| Store::open(&tmp.path().join(name)).unwrap();
    let alice = profile("alice");
    let bob = profile("bob");
    let eve = profile("eve");
    let device = profile("device");
    let account = bob.identity().public_key();
    let device_key = device.identity().public_key();
    let capsule = bob.authorize_device(&device_key).unwrap();
    assert!(
        device
            .finish_pairing(&capsule, &alice.identity().public_key())
            .is_err()
    );
    device.finish_pairing(&capsule, &account).unwrap();
    drop(device);
    let device = profile("device");
    assert_eq!(device.identity().public_key(), device_key);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let client = Client::new(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
    let state = Server::open(&tmp.path().join("tracker")).unwrap();
    let app = router(state, tmp.path().join("web"));
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let c = alice
        .save_named_circle(None, "engineers", "crs.land")
        .unwrap();
    alice
        .change_member(&c.id, &bob.identity().mail_address(), "Bob", true)
        .unwrap();
    let initial = alice
        .pending_circle_mail()
        .unwrap()
        .into_iter()
        .find(|m| m.inbox == inbox(&account))
        .unwrap();
    assert!(initial.open(eve.identity()).is_err());
    upload(&alice, &client).await;
    drop(alice); // Recipient was offline when the owner sent the invite.
    let mut invalid = ReadInbox::new(eve.identity(), 0).unwrap();
    invalid.author = account.clone();
    assert!(client.read_mail(&invalid).await.is_err());
    download(&bob, &client).await;
    assert!(bob.circles().unwrap()[0].pending);
    bob.choose_circle(&c.owner, &c.id, true).unwrap();
    let hint = bob.owned_audience("https://crs.land/o/engineers").unwrap();
    let post = bob.publish(hint.attach("Walk?").unwrap(), None).unwrap();
    assert_eq!(
        post.body,
        format!("<!-- mdt.audience {{\"id\":\"{}\"}} -->\n\nWalk?", c.id)
    );
    upload(&bob, &client).await;
    download(&device, &client).await;
    assert!(device.circles().unwrap().is_empty());
    assert!(initial.open(device.identity()).is_err());
    device
        .request_device_post(&account, "From my device")
        .unwrap();
    upload(&device, &client).await;
    download(&bob, &client).await;
    let links = bob.paired_devices().unwrap();
    let pending = links[0].pending.as_ref().unwrap();
    assert_eq!(pending.body, "From my device");
    let approved = bob
        .approve_device_post(&device_key, &pending.signature)
        .unwrap();
    assert_eq!(approved.metadata.author, account);
    assert_eq!(approved.body, pending.body);
    approved.verify().unwrap();
    bob.revoke_device(&device_key).unwrap();
    device
        .request_device_post(&account, "After revocation")
        .unwrap();
    upload(&device, &client).await;
    download(&bob, &client).await;
    assert!(bob.paired_devices().unwrap().is_empty());
    assert!(
        bob.change_member(&c.id, &eve.identity().mail_address(), "Eve", true)
            .is_err()
    );
    let alice = profile("alice");
    alice.receive_public(&post).unwrap();
    assert!(alice.feed(None, false, None).unwrap().posts.contains(&post));
    alice
        .change_member(&c.id, &eve.identity().mail_address(), "Eve", true)
        .unwrap();
    upload(&alice, &client).await;
    download(&device, &client).await;
    assert!(device.circles().unwrap().is_empty());
    download(&bob, &client).await;
    assert_eq!(bob.circles().unwrap()[0].members.len(), 3);
    alice.change_member(&c.id, &account, "", false).unwrap();
    upload(&alice, &client).await;
    client.put_mail(&initial).await.unwrap(); // Older snapshots cannot undo removal.
    download(&bob, &client).await;
    assert!(bob.circles().unwrap().is_empty());
    assert!(bob.owned_audience("https://crs.land/o/engineers").is_err());
    download(&device, &client).await;
    assert!(device.circles().unwrap().is_empty());
    download(&eve, &client).await;
    assert_eq!(eve.circles().unwrap()[0].members.len(), 2);
    assert!(
        eve.circles().unwrap()[0]
            .members
            .iter()
            .all(|m| m.author != account)
    );
    server.abort();
}
