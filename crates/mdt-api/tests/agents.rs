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
        circle_id: None,
        body: body.into(),
        reply_to: None,
        attachments: vec![],
        idempotency_key: Some(key.into()),
        resolve_mentions: false,
        destinations: vec![],
    }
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
            circle_id: None,
            body: "Post with media".into(),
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

#[tokio::test]
async fn circle_posts_keep_request_identity_through_renames() {
    let root = tempfile::tempdir().unwrap();
    let app = host(root.path());
    let circle = app
        .call(Request::SaveCircle {
            id: None,
            label: "oakland-friends".into(),
        })
        .await
        .unwrap();
    let id = circle["id"].as_str().unwrap().to_string();
    let req = |target: Option<String>| {
        let mut request = post("Walk?", "circle-job");
        if let Request::Post { circle_id, .. } = &mut request {
            *circle_id = target;
        }
        request
    };
    let first = app.call(req(Some(id.clone()))).await.unwrap();
    assert!(first["post"]["body"].as_str().unwrap().contains(&id));
    app.call(Request::SaveCircle {
        id: Some(id.clone()),
        label: "east-bay".into(),
    })
    .await
    .unwrap();
    let retry = app.call(req(Some(id))).await.unwrap();
    assert_eq!(retry["post"], first["post"]);
    assert_eq!(retry["replayed"], true);
    assert!(app.call(req(None)).await.is_err());
}

#[tokio::test]
async fn enabling_the_circle_inbox_persists_through_the_normal_rpc() {
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
    let root = tempfile::tempdir().unwrap();
    let app = host(root.path());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut config = app.discovery.config().unwrap();
    config.url = format!("http://{}", listener.local_addr().unwrap());
    app.discovery.configure(config).unwrap();
    let relay = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut input = BufReader::new(&mut socket);
        let mut line = String::new();
        input.read_line(&mut line).await.unwrap();
        assert_eq!(line, "POST /v1/circle-mail/read HTTP/1.1\r\n");
        let mut length = None;
        loop {
            line.clear();
            assert!(input.read_line(&mut line).await.unwrap() > 0);
            if line == "\r\n" {
                break;
            }
            if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                length = Some(value.trim().parse::<usize>().unwrap());
            }
        }
        let mut body = vec![0; length.unwrap()];
        input.read_exact(&mut body).await.unwrap();
        let read: mdt_core::circle_mail::ReadInbox = serde_json::from_slice(&body).unwrap();
        read.verify(mdt_core::now()).unwrap();
        socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n[]").await.unwrap();
    });
    app.call(Request::SyncCircles).await.unwrap();
    relay.await.unwrap();
    assert_eq!(
        app.store.setting("circle-sync").unwrap().as_deref(),
        Some("on")
    );
    app.store.set_setting("circle-sync", "off").unwrap();
    assert!(app.store.set_setting("circle-sync", "invalid").is_err());
}
