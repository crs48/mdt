#![cfg(feature = "server")]
use mdt_core::{Identity, Store};
use mdt_net::Node;
use mdt_tracker::{
    client::Client,
    protocol::{Announcement, PublicPost},
    server::{Server, router},
};
use std::sync::Arc;

#[tokio::test]
async fn large_verified_documents_use_separate_search_pages() -> anyhow::Result<()> {
    use mdt_core::{
        Document,
        document::{MAX_BODY, MAX_HEADER},
        proof,
    };
    use sha2::{Digest, Sha256};

    let profile = tempfile::tempdir()?;
    let data = tempfile::tempdir()?;
    let store = Store::open(profile.path())?;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let client = Client::new(&format!("http://{}", listener.local_addr()?))?;
    let app = router(Server::open(data.path())?, data.path().join("web"));
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    // Sign an exact-limit TOML header. The archive must preserve the comment
    // byte for byte even though it doesn't appear in the metadata projection.
    let mut full = Document::create(store.identity(), "Full", "x".repeat(MAX_BODY), None, None)?;
    let padding = MAX_HEADER - full.header.len() - 2;
    full.header.push_str(&format!("#{}\n", "x".repeat(padding)));
    full.id = hex::encode(Sha256::digest(full.canonical_markdown()?));
    full.signature = proof::sign(store.identity(), std::slice::from_ref(&full.id))?.remove(0);
    assert!(full.to_markdown()?.len() > 300 * 1024);
    // JSON escaping makes a second, smaller file nearly fill the wire budget.
    let escaped = store.publish("\\".repeat(250 * 1024), None)?;
    let mut ids = Vec::new();
    for post in [full, escaped] {
        assert!(serde_json::to_vec(&post)?.len() > 300 * 1024);
        client
            .cache_post(&PublicPost::create(store.identity(), post.clone())?)
            .await?;
        assert_eq!(client.read_post(&post.id).await?, post);
        ids.push(post.id);
    }
    let first = client.search(Default::default()).await?;
    assert_eq!(first.posts.len(), 1);
    assert!(first.next.is_some());
    let second = client
        .search(mdt_core::catalog::Query {
            cursor: first.next,
            ..Default::default()
        })
        .await?;
    assert_eq!(second.posts.len(), 1);
    assert!(second.next.is_none());
    let mut received = vec![first.posts[0].id.clone(), second.posts[0].id.clone()];
    received.sort();
    ids.sort();
    assert_eq!(ids, received);
    server.abort();
    Ok(())
}

#[test]
fn tracker_cache_converges_on_revision_heads_when_documents_arrive_out_of_order() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(&root.path().join("profile")).unwrap();
    let original = store.publish("Original".into(), None).unwrap();
    let first = store
        .revise(vec![original.id.clone()], "First".into(), vec![], None)
        .unwrap();
    let second = store
        .revise(vec![first.id.clone()], "Second".into(), vec![], None)
        .unwrap();
    let registry =
        mdt_tracker::registry::Registry::open(&root.path().join("tracker.sqlite")).unwrap();
    registry.cache_document(&second).unwrap();
    assert!(
        registry
            .search(Default::default())
            .unwrap()
            .posts
            .is_empty()
    );
    registry.cache_document(&original).unwrap();
    registry.cache_document(&first).unwrap();
    assert_eq!(
        registry.search(Default::default()).unwrap().posts,
        vec![second]
    );
    assert_eq!(registry.document(&original.id).unwrap(), original);
}

#[tokio::test]
async fn signed_discovery_public_cache_and_media_work_over_http() {
    let data = tempfile::tempdir().unwrap();
    let peer = tempfile::tempdir().unwrap();
    let state = Server::open(data.path()).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let app = router(state.clone(), data.path().join("web"));
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let client = Client::new(&origin).unwrap();
    assert_eq!(
        client.info().await.unwrap()["private_contact_discovery"],
        false
    );
    let store = Arc::new(Store::open(peer.path()).unwrap());
    let node = Node::start(store.clone(), true).await.unwrap();
    let file = peer.path().join("public.txt");
    std::fs::write(&file, b"Signed public attachment").unwrap();
    let media = store.blobs().import(&file).unwrap();
    let post = store
        .publish_with_attachments("Public Markdown".into(), None, vec![media.clone()])
        .unwrap();
    let announcement = Announcement::create(
        store.identity(),
        node.ticket().unwrap(),
        vec![post.id.clone()],
        mdt_core::now(),
    )
    .unwrap();
    client.announce(&announcement).await.unwrap();
    assert_eq!(
        client.providers(&post.id).await.unwrap()[0].presence.author,
        store.identity().public_key()
    );
    assert!(
        client
            .presence(&store.identity().public_key())
            .await
            .unwrap()
            .is_some()
    );
    let mut tampered = announcement.clone();
    tampered.presence.posts = vec!["f".repeat(64)];
    assert!(client.announce(&tampered).await.is_err());
    client
        .cache_post(&PublicPost::create(store.identity(), post.clone()).unwrap())
        .await
        .unwrap();
    client.upload_media(&store, &media).await.unwrap();
    assert_eq!(client.read_post(&post.id).await.unwrap(), post);
    let bytes = reqwest::get(format!("{origin}/v1/media/{}", media.hash))
        .await
        .unwrap()
        .bytes()
        .await
        .unwrap();
    assert_eq!(&bytes[..], b"Signed public attachment");
    let private =
        mdt_core::Document::create(&Identity::generate(), "Other", "Private".into(), None, None)
            .unwrap();
    assert!(
        client
            .cache_post(&PublicPost {
                post: private,
                published_at: mdt_core::now(),
                signature: "a".repeat(128),
            })
            .await
            .is_err()
    );
    let raw = reqwest::Client::new();
    let response = raw
        .post(format!("{origin}/v1/lookup"))
        .json(
            &serde_json::json!({"accounts":[{"platform":"email","account":"person@example.test"}]}),
        )
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 400);
    let mut value = serde_json::to_value(&announcement).unwrap();
    value["phone_number"] = serde_json::json!("+12025550123");
    assert_eq!(
        raw.post(format!("{origin}/v1/announce"))
            .json(&value)
            .send()
            .await
            .unwrap()
            .status(),
        422
    );
    assert!(
        state
            .registry
            .providers(&post.id, mdt_core::now() + 901)
            .unwrap()
            .is_empty()
    );
    let (withdrawal, _) = store
        .withdraw(&post.id, "Removed from public indexing".into())
        .unwrap();
    client
        .cache_post(&PublicPost::create(store.identity(), withdrawal.clone()).unwrap())
        .await
        .unwrap();
    assert!(client.read_post(&post.id).await.is_err());
    assert_eq!(client.read_post(&withdrawal.id).await.unwrap(), withdrawal);
    assert!(client.providers(&post.id).await.unwrap().is_empty());
    assert!(
        state
            .registry
            .search(Default::default())
            .unwrap()
            .posts
            .is_empty()
    );
    let response = raw
        .get(format!("{origin}/v1/media/{}", media.hash))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 404);
    assert_eq!(response.headers()["cache-control"], "no-store");
    assert!(state.blobs.available(&media));
    server.abort();
}

#[test]
fn tracker_withdrawal_retains_bodies_but_removes_fts_and_respects_shared_media() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(&root.path().join("profile")).unwrap();
    let media_path = root.path().join("media.txt");
    std::fs::write(&media_path, "Shared retained bytes").unwrap();
    let media = store.blobs().import(&media_path).unwrap();
    let original = store
        .publish_with_attachments("Original unique phrase".into(), None, vec![media.clone()])
        .unwrap();
    let revision = store
        .revise(
            vec![original.id.clone()],
            "Revised unique phrase".into(),
            vec![media.clone()],
            None,
        )
        .unwrap();
    let other = store
        .publish_with_attachments("Still public".into(), None, vec![media.clone()])
        .unwrap();
    let (withdrawal, _) = store.withdraw(&original.id, String::new()).unwrap();
    let path = root.path().join("tracker.sqlite");
    let registry = mdt_tracker::registry::Registry::open(&path).unwrap();
    registry.cache_document(&original).unwrap();
    registry.cache_document(&withdrawal).unwrap();
    registry.cache_document(&revision).unwrap();
    assert!(registry.document(&original.id).is_err());
    assert!(registry.document(&revision.id).is_err());
    assert!(registry.media(&media.hash).is_err());
    registry.cache_document(&other).unwrap();
    assert!(registry.media(&media.hash).is_ok());
    assert_eq!(
        registry.search(Default::default()).unwrap().posts,
        vec![other]
    );
    drop(registry);
    // A reopened tracker must not rebuild removed full-text entries from retained bodies.
    let registry = mdt_tracker::registry::Registry::open(&path).unwrap();
    assert!(
        registry
            .search(mdt_core::catalog::Query {
                text: "unique phrase".into(),
                ..Default::default()
            })
            .unwrap()
            .posts
            .is_empty()
    );
    let cache = rusqlite::Connection::open(&path).unwrap();
    assert_eq!(
        cache
            .query_row("SELECT count(*) FROM documents", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        4
    );
    assert_eq!(
        cache
            .query_row("SELECT count(*) FROM search", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
}

#[tokio::test]
async fn corrupt_media_never_becomes_public_and_presence_cannot_change_keys() {
    let data = tempfile::tempdir().unwrap();
    let peer = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(peer.path()).unwrap());
    let node = Node::start(store.clone(), true).await.unwrap();
    let other = Identity::generate();
    assert!(Announcement::create(&other, node.ticket().unwrap(), vec![], mdt_core::now()).is_err());
    let state = Server::open(data.path()).unwrap();
    let file = peer.path().join("example.txt");
    std::fs::write(&file, b"right").unwrap();
    let media = store.blobs().import(&file).unwrap();
    let post = store
        .publish_with_attachments("Media".into(), None, vec![media.clone()])
        .unwrap();
    state.registry.cache_document(&post).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let app = router(state.clone(), data.path().join("web"));
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let response = reqwest::Client::new()
        .put(format!("{origin}/v1/media/{}", media.hash))
        .body("wrong")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 400);
    assert!(!state.blobs.available(&media));
    server.abort();
}

#[tokio::test]
async fn search_is_paginated_author_filtered_and_downloads_verified_media() {
    let data = tempfile::tempdir().unwrap();
    let peer = tempfile::tempdir().unwrap();
    let reader = tempfile::tempdir().unwrap();
    let state = Server::open(data.path()).unwrap();
    let store = Store::open(peer.path()).unwrap();
    let file = peer.path().join("report.txt");
    std::fs::write(&file, "report attachment").unwrap();
    let media = store.blobs().import(&file).unwrap();
    let wanted = store
        .publish_with_attachments("Lunar report".into(), None, vec![media.clone()])
        .unwrap();
    for body in ["Lunar report two", "Unrelated"] {
        let post = store.publish(body.into(), None).unwrap();
        state.registry.cache_document(&post).unwrap();
    }
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let app = router(state, data.path().join("web"));
    let task = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let client = Client::new(&origin).unwrap();
    client
        .cache_post(&PublicPost::create(store.identity(), wanted.clone()).unwrap())
        .await
        .unwrap();
    client.upload_media(&store, &media).await.unwrap();
    let page = client
        .search(mdt_core::catalog::Query {
            text: "Lunar report".into(),
            limit: Some(1),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(page.posts.len(), 1);
    assert!(page.next.is_some());
    let next = client
        .search(mdt_core::catalog::Query {
            text: "Lunar report".into(),
            limit: Some(1),
            cursor: page.next,
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(next.posts.len(), 1);
    assert_ne!(page.posts[0].id, next.posts[0].id);
    assert!(next.next.is_none());
    let empty = client
        .search(mdt_core::catalog::Query {
            author: Some(Identity::generate().public_key()),
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(empty.posts.is_empty());
    let store = Store::open(reader.path()).unwrap();
    let downloaded = client.read_post(&wanted.id).await.unwrap();
    store.receive_public(&downloaded).unwrap();
    assert!(store.public_attachment(&media.hash).unwrap().is_none());
    store.blobs().import(&file).unwrap();
    assert!(!store.public_media_available(&media).unwrap());
    assert!(client.upload_media(&store, &media).await.is_err());
    client.download_media(&store, &media).await.unwrap();
    assert!(store.public_media_available(&media).unwrap());
    assert!(store.blobs().available(&media));
    task.abort();
}
