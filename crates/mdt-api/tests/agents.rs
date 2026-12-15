use mdt_api::{Host, Request};
use mdt_core::{
    Store,
    catalog::{Catalog, Query},
};
use mdt_social::Social;
use serde_json::json;
use std::sync::Arc;
fn host(root: &std::path::Path) -> Arc<Host> {
    let store = Arc::new(Store::open(root).unwrap());
    let social = Arc::new(Social::open(store.clone(), Arc::new(|_| {})).unwrap());
    Arc::new(Host::new(store, social, true).unwrap())
}
fn post(body: &str, key: &str) -> Request {
    Request::Post {
        body: body.into(),
        witness_policy: None,
        reply_to: None,
        attachments: vec![],
        idempotency_key: Some(key.into()),
        resolve_mentions: false,
        destinations: vec![],
    }
}

#[tokio::test]
async fn witness_policy_is_opt_in_and_failure_never_undoes_a_save() -> anyhow::Result<()> {
    let root = tempfile::tempdir()?;
    let app = host(root.path());
    let path = root.path().join("pins.json");
    let request = || -> serde_json::Result<Request> {
        serde_json::from_value(json!({
            "method": "post", "body": "Public", "resolve_mentions": false,
            "witness_policy": path, "idempotency_key": "publication",
        }))
    };
    std::fs::write(&path, b"{}")?;
    assert!(app.call(request()?).await.is_err());
    assert!(app.store.public_page(0)?.posts.is_empty());

    // Each test endpoint closes the connection immediately.
    let mut endpoints = Vec::new();
    let mut servers = Vec::new();
    for i in 0..3 {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        endpoints.push(json!({
            "origin": format!("http://{}", listener.local_addr()?),
            "key": format!("{i:064x}"),
        }));
        servers.push(tokio::spawn(
            async move { listener.accept().await.map(drop) },
        ));
    }
    let policy = json!({"community":"test", "witnesses":endpoints});
    std::fs::write(&path, serde_json::to_vec(&policy)?)?;
    let result = app.call(request()?).await?;
    for server in servers {
        tokio::time::timeout(std::time::Duration::from_secs(2), server).await???;
    }
    assert_eq!(result["witness"]["status"], "failed");
    assert!(result["witness"]["witnessed_at"].is_null());
    assert_eq!(result["post"]["id"], app.store.public_page(0)?.posts[0].id);
    let replay = app.call(post("Public", "publication")).await?;
    assert_eq!(replay["replayed"], true);
    assert!(replay.get("witness").is_none());

    let private =
        mdt_core::Document::create(app.store.identity(), "Local", "Private".into(), None, None)?;
    app.store.import_document(&private.to_markdown()?)?;
    let revision = app
        .call(Request::Revise {
            parents: vec![private.id],
            body: "Private correction".into(),
            attachments: vec![],
            keep_media: true,
            idempotency_key: None,
            witness_policy: Some(path),
        })
        .await?;
    assert_eq!(revision["availability"], "private_local");
    assert_eq!(revision["witness"]["status"], "failed");
    assert_eq!(revision["witness"]["observations"], json!([]));
    assert_eq!(app.store.public_page(0)?.posts.len(), 1);
    Ok(())
}

#[tokio::test]
async fn live_app_bridge_retries_conflicts_and_restart_are_safe() {
    let root = tempfile::tempdir().unwrap();
    let app = host(root.path());
    let server = mdt_api::listen(app.clone()).await.unwrap();
    let first = mdt_api::remote(root.path(), &post("Agent post", "job-1"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(first["ok"], true);
    let id = first["data"]["post"]["id"].clone();
    let retry = mdt_api::remote(root.path(), &post("Agent post", "job-1"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(retry["data"]["post"]["id"], id);
    assert_eq!(retry["data"]["replayed"], true);
    let conflict = mdt_api::remote(root.path(), &post("Different post", "job-1"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(conflict["error"]["code"], "idempotency_conflict");
    let catalog = Catalog::open(root.path()).unwrap();
    assert_eq!(
        catalog.search(Query::default(), false).unwrap().posts.len(),
        1
    );
    drop(server);
    drop(app);
    tokio::task::yield_now().await;
    let restarted = host(root.path());
    let retry = restarted.call(post("Agent post", "job-1")).await.unwrap();
    assert_eq!(retry["post"]["id"], id);
}
#[tokio::test]
async fn agent_posts_reach_peer_with_media() {
    let source = tempfile::tempdir().unwrap();
    let target = tempfile::tempdir().unwrap();
    let a = host(source.path());
    let b = host(target.path());
    let media = source.path().join("notes.txt");
    std::fs::write(&media, b"An attached file").unwrap();
    let published = a
        .call(Request::Post {
            body: "Post with media".into(),
            witness_policy: None,
            reply_to: None,
            attachments: vec![media],
            idempotency_key: Some("media".into()),
            resolve_mentions: false,
            destinations: vec![],
        })
        .await
        .unwrap();
    let ticket = a.call(Request::Ticket).await.unwrap()["ticket"]
        .as_str()
        .unwrap()
        .to_owned();
    let sync = b
        .call(Request::Sync {
            ticket,
            author: None,
        })
        .await
        .unwrap();
    assert_eq!(sync["received"], 1);
    assert_eq!(sync["media_received"], 1);
    let post = b
        .store
        .get(published["post"]["id"].as_str().unwrap())
        .unwrap()
        .unwrap();
    assert!(b.store.blobs().available(&post.metadata.attachments[0]));
    post.verify().unwrap();
    a.node().await.unwrap().close().await;
    b.node().await.unwrap().close().await;
}
#[tokio::test]
async fn local_bridge_rejects_unauthenticated_requests() {
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpStream,
    };
    let root = tempfile::tempdir().unwrap();
    let app = host(root.path());
    let _server = mdt_api::listen(app).await.unwrap();
    let endpoint: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.path().join("agent-endpoint.json")).unwrap())
            .unwrap();
    let mut socket = TcpStream::connect(endpoint["address"].as_str().unwrap())
        .await
        .unwrap();
    let frame = serde_json::to_vec(
        &json!({"token":"wrong","request":{"method":"post","body":"Unauthorized"}}),
    )
    .unwrap();
    socket.write_u32(frame.len() as u32).await.unwrap();
    socket.write_all(&frame).await.unwrap();
    assert_eq!(socket.read(&mut [0; 1]).await.unwrap(), 0);
    assert_eq!(
        Catalog::open(root.path())
            .unwrap()
            .stats(false)
            .unwrap()
            .posts,
        0
    );
}
