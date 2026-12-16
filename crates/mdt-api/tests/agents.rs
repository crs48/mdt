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
            interaction: None,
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
            circle_id: None,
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

#[tokio::test]
async fn disconnected_circle_members_can_read_and_decline_but_cannot_participate() {
    let root = tempfile::tempdir().unwrap();
    let app = host(root.path());
    let own = app.store.save_circle(None, "legacy").unwrap();
    let body = app
        .store
        .owned_audience(&own.id)
        .unwrap()
        .attach("Existing post")
        .unwrap();
    let original = app.store.publish(body.clone(), None).unwrap();
    let other_root = tempfile::tempdir().unwrap();
    let other = host(other_root.path());
    let circle = other
        .store
        .save_named_circle(None, "engineers", "host.example")
        .unwrap();
    let ticket = other
        .store
        .circle_invitation(&circle.id, &app.store.identity().mail_address(), true)
        .unwrap();
    let invitation = serde_json::from_str(&ticket).unwrap();
    app.store
        .receive_circle_mail(
            &mdt_core::circle_mail::MailItem {
                cursor: 1,
                envelope: invitation,
            },
            "test-mail",
        )
        .unwrap();
    let mut explicit = post("New post", "explicit");
    if let Request::Post { circle_id, .. } = &mut explicit {
        *circle_id = Some(own.id.clone());
    }
    let mut reply = post("Reply", "reply");
    if let Request::Post { reply_to, .. } = &mut reply {
        *reply_to = Some(original.id.clone());
    }
    for request in [
        Request::SaveCircle {
            id: None,
            label: "no-login".into(),
        },
        Request::SaveCircle {
            id: Some(own.id.clone()),
            label: "renamed".into(),
        },
        Request::VerifyCircleIdentity { publish: false },
        Request::CopyCircleMembers {
            id: own.id.clone(),
            source_owner: circle.owner.clone(),
            source_id: circle.id.clone(),
        },
        Request::CircleInvitation {
            id: own.id.clone(),
            recipient: circle.owner.clone(),
            active: true,
            name: String::new(),
        },
        Request::ChooseCircle {
            owner: circle.owner.clone(),
            id: circle.id.clone(),
            active: true,
        },
        Request::AcceptCircle { ticket },
        Request::Revise {
            interaction: None,
            parents: vec![original.id.clone()],
            body: "Revised circle post".into(),
            witness_policy: None,
            attachments: vec![],
            keep_media: true,
            idempotency_key: None,
        },
        explicit,
        reply,
        post(&body, "inline"),
    ] {
        let err = app.call(request).await.unwrap_err();
        assert!(err.to_string().contains("Connect Bluesky"), "{err:#}");
    }
    assert_eq!(app.store.get(&original.id).unwrap().unwrap().body, body);
    let stored = app.call(Request::Circles).await.unwrap();
    assert_eq!(stored.as_array().unwrap().len(), 2);
    assert!(
        stored
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["pending"] == true && c["id"] == circle.id)
    );
    app.call(Request::ChooseCircle {
        owner: circle.owner,
        id: circle.id,
        active: false,
    })
    .await
    .unwrap();
    assert_eq!(app.store.circles().unwrap().len(), 1);
    app.call(post("Still public", "public")).await.unwrap();
}

async fn relay_request(socket: &mut tokio::net::TcpStream, route: &str) -> anyhow::Result<Vec<u8>> {
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
    let mut input = BufReader::new(socket);
    let mut line = String::new();
    input.read_line(&mut line).await?;
    assert_eq!(line, format!("POST /v1/circle-mail/{route} HTTP/1.1\r\n"));
    let mut length = None;
    loop {
        line.clear();
        assert!(input.read_line(&mut line).await? > 0);
        if line == "\r\n" {
            break;
        }
        if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
            length = Some(value.trim().parse::<usize>()?);
        }
    }
    let mut body = vec![0; length.unwrap()];
    input.read_exact(&mut body).await?;
    Ok(body)
}

async fn relay_read(listener: &tokio::net::TcpListener) -> anyhow::Result<()> {
    use tokio::io::AsyncWriteExt;
    let (mut socket, _) = listener.accept().await?;
    let body = relay_request(&mut socket, "read").await?;
    let read: mdt_core::circle_mail::ReadInbox = serde_json::from_slice(&body)?;
    read.verify(mdt_core::now())?;
    socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n[]").await?;
    Ok(())
}

#[tokio::test]
async fn enabling_the_circle_inbox_persists_through_the_normal_rpc() {
    let root = tempfile::tempdir().unwrap();
    let app = host(root.path());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut config = app.discovery.config().unwrap();
    config.url = format!("http://{}", listener.local_addr().unwrap());
    app.discovery.configure(config).unwrap();
    let relay = tokio::spawn(async move { relay_read(&listener).await.unwrap() });
    app.call(Request::SyncCircles).await.unwrap();
    relay.await.unwrap();
    assert_eq!(
        app.store.setting("circle-sync").unwrap().as_deref(),
        Some("on")
    );
    app.store.set_setting("circle-sync", "off").unwrap();
    assert!(app.store.set_setting("circle-sync", "invalid").is_err());
}

#[tokio::test]
async fn cancelling_a_contact_card_during_an_upload_skips_it_and_sends_the_next_request()
-> anyhow::Result<()> {
    use mdt_core::circle_mail::Envelope;
    use tokio::io::AsyncWriteExt;
    let root = tempfile::tempdir()?;
    let app = host(root.path());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let mut config = app.discovery.config()?;
    config.url = format!("http://{}", listener.local_addr()?);
    app.discovery.configure(config)?;
    let settings = |card: serde_json::Value| {
        json!({
            "type":"settings","settings":{
                "requests":"mutuals","calls":"mutuals","automatic":false,"selected":[],"card":card
            }
        })
    };
    let act = |action| app.store.connect_action(serde_json::from_value(action)?);
    act(settings(
        json!({"service":"telegram","link":"@private_test"}),
    ))?;
    for name in ["bob", "carol"] {
        let peer = Store::open(&root.path().join(name))?;
        app.store
            .receive_public(&peer.publish("Hello".into(), None)?)?;
        let author = peer.identity().public_key();
        act(json!({"type":"send","kind":"request","author":author}))?;
        if name == "bob" {
            act(json!({"type":"send","kind":"card","author":author}))?;
        }
    }
    let queued = app.store.pending_circle_mail()?;
    assert_eq!(queued.len(), 3);
    let relay = async {
        relay_read(&listener).await?;
        for index in [0, 2] {
            let (mut socket, _) = listener.accept().await?;
            let body = relay_request(&mut socket, "put").await?;
            let mail: Envelope = serde_json::from_slice(&body)?;
            assert_eq!(mail.slot, queued[index].slot);
            if index == 0 {
                // Remove the card before acknowledging the first request.
                assert_eq!(act(settings(serde_json::Value::Null))?.pending, 2);
            }
            socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 4\r\nConnection: close\r\n\r\nnull").await?;
        }
        Ok::<_, anyhow::Error>(())
    };
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        tokio::try_join!(app.sync_circles(), relay)
    })
    .await??;
    assert!(app.store.pending_circle_mail()?.is_empty());
    Ok(())
}
