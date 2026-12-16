#![cfg(feature = "server")]

use anyhow::Result;
use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode},
    response::Response,
};
use http_body_util::BodyExt;
use mdt_core::{
    Store,
    circle_mail::{MailItem, ReadInbox},
    connect::Kind,
};
use mdt_tracker::server::{Server, router};
use serde_json::{Value, json};
use tower::ServiceExt;

// Drive the HTTP routes and SQLite backing store in process, without opening a socket.
const READ: &str = "/v1/circle-mail/read";
const PUT: &str = "/v1/circle-mail/put";

async fn post(app: &Router, path: &str, body: &impl serde::Serialize) -> Result<Response> {
    let req = Request::post(path)
        .header("content-type", "application/json")
        .body(Body::from(serde_json::to_vec(body)?))?;
    Ok(app.clone().oneshot(req).await?)
}

async fn read(app: &Router, request: ReadInbox) -> Result<Vec<MailItem>> {
    let response = post(app, READ, &request).await?;
    assert_eq!(response.status(), StatusCode::OK);
    Ok(serde_json::from_slice(
        &response.into_body().collect().await?.to_bytes(),
    )?)
}

fn act(store: &Store, action: Value) -> Result<()> {
    store.connect_action(serde_json::from_value(action)?)?;
    Ok(())
}

async fn upload(store: &Store, app: &Router) -> Result<()> {
    for envelope in store.pending_circle_mail()? {
        // Retry after a lost acknowledgement.
        for _ in 0..2 {
            assert_eq!(post(app, PUT, &envelope).await?.status(), StatusCode::OK);
        }
        store.sent_circle_mail(&envelope)?;
    }
    Ok(())
}

async fn download(store: &Store, app: &Router) -> Result<()> {
    let cursor = store
        .setting("test-inbox-cursor")?
        .map(|v| v.parse())
        .transpose()?
        .unwrap_or(0);
    let request = ReadInbox::new(store.identity(), cursor)?;
    for item in read(app, request).await? {
        store.receive_circle_mail(&item, "test-inbox-cursor")?;
    }
    Ok(())
}

#[tokio::test]
async fn private_connections_and_circles_share_the_relay_without_publishing() -> Result<()> {
    let root = tempfile::tempdir()?;
    let profile = |name: &str| Store::open(&root.path().join(name));
    let alice = profile("alice")?;
    let bob = profile("bob")?;
    let a = alice.identity().public_key();
    let b = bob.identity().public_key();
    let topic = bob.publish("What makes a good conversation?".into(), None)?;
    alice.receive_public(&topic)?;
    bob.receive_public(&alice.publish("Hello!".into(), None)?)?;
    alice.follow(&b, "Bob", true)?;
    bob.follow(&a, "Alice", true)?;
    let before_a = alice.public_page(0)?.posts;
    let before_b = bob.public_page(0)?.posts;
    let server = Server::open(&root.path().join("tracker"))?;
    let app = router(server, root.path().join("web"));
    for (store, handle) in [(&alice, "@alice_private"), (&bob, "@bob_private")] {
        act(
            store,
            json!({"type":"settings", "settings":{
                "requests":"mutuals", "calls":"mutuals", "automatic":false, "selected":[],
                "card":{"service":"telegram","link":handle}
            }}),
        )?;
    }
    act(&alice, json!({"type":"send","kind":"request","author":b}))?;
    upload(&alice, &app).await?;
    download(&bob, &app).await?;
    let request = bob.connect_state()?;
    assert_eq!(request.invitations.len(), 1);
    assert_eq!(request.invitations[0].kind, Kind::Request);
    assert_eq!(request.invitations[0].author, a);
    assert!(request.contacts.is_empty());
    assert!(bob.pending_circle_mail()?.is_empty());

    drop(alice); // Bob can reply while Alice is offline.
    act(&bob, json!({"type":"send","kind":"card","author":a}))?;
    let circle = bob.save_circle(None, "friends")?;
    bob.change_member(&circle.id, &a, "Alice", true)?;
    upload(&bob, &app).await?;
    let alice = profile("alice")?;
    download(&alice, &app).await?;
    assert!(alice.circles()?[0].pending);
    let reply = alice.connect_state()?;
    assert_eq!(reply.contacts[0].author, b);
    assert_eq!(reply.contacts[0].card.link, "https://t.me/bob_private");

    let call = format!("https://tracker.test/#call={}", "ab".repeat(32));
    let write = format!("https://tracker.test/#compose={}", "cd".repeat(32));
    act(
        &alice,
        json!({"type":"send","author":b,"kind":"talk","post":topic.id,"share":true}),
    )?;
    for (kind, link) in [("call", &call), ("write", &write)] {
        act(
            &alice,
            json!({"type":"send","author":b,"kind":kind,"link":link}),
        )?;
    }
    upload(&alice, &app).await?;
    let eve = profile("eve")?;
    let mut forged = ReadInbox::new(eve.identity(), 0)?;
    forged.author = b.clone();
    assert_eq!(
        post(&app, READ, &forged).await?.status(),
        StatusCode::BAD_REQUEST
    );
    let page = read(&app, ReadInbox::new(bob.identity(), 0)?).await?;
    assert!(!page.is_empty());
    for item in &page {
        assert!(item.envelope.open(eve.identity()).is_err());
        let wire = serde_json::to_string(item)?;
        for secret in [call.as_str(), &write, &topic.id, "alice_private"] {
            assert!(!wire.contains(secret));
        }
    }
    download(&bob, &app).await?;
    let state = bob.connect_state()?;
    let find = |kind| state.invitations.iter().find(|i| i.kind == kind).unwrap();
    assert_eq!(find(Kind::Talk).post.as_ref(), Some(&topic.id));
    assert_eq!(
        find(Kind::Talk).card.as_ref().unwrap().link,
        "https://t.me/alice_private"
    );
    assert_eq!(find(Kind::Call).link.as_ref(), Some(&call));
    assert_eq!(find(Kind::Write).link.as_ref(), Some(&write));

    // Dismissing a talk invite sends nothing. A complete replay must not resurrect it.
    act(&bob, json!({"type":"dismiss","id":find(Kind::Talk).id}))?;
    assert!(bob.pending_circle_mail()?.is_empty());
    for item in page {
        bob.receive_circle_mail(&item, "fresh-cursor")?;
    }
    let after = bob.connect_state()?;
    assert!(after.invitations.iter().all(|i| i.kind != Kind::Talk));
    assert_eq!(after.contacts[0].card.link, "https://t.me/alice_private");
    assert_eq!(alice.public_page(0)?.posts, before_a);
    assert_eq!(bob.public_page(0)?.posts, before_b);
    Ok(())
}
