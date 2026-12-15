#![cfg(feature = "server")]

use anyhow::Result;
use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode},
    response::Response,
};
use ed25519_dalek::{Signer, SigningKey};
use http_body_util::BodyExt;
use mdt_tracker::{
    archive::Archive,
    config::{Config, WitnessConfig},
    server::{Server, router},
};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tower::ServiceExt;

async fn request(app: &Router, path: &str, body: &Value) -> Response {
    let request = Request::post(path)
        .header("Content-Type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    app.clone().oneshot(request).await.unwrap()
}

async fn post(app: &Router, path: &str, body: &Value) -> Result<Value> {
    let response = request(app, path, body).await;
    assert_eq!(response.status(), StatusCode::OK);
    Ok(serde_json::from_slice(
        &response.into_body().collect().await?.to_bytes(),
    )?)
}

// Independently construct the v1 recipient and slot statements that shipped
// with 37147ed. The relay never needs the recipient's decryption key.
fn signed(key: &SigningKey, domain: &[u8], fields: Value) -> String {
    let msg = [domain, fields.to_string().as_bytes()].concat();
    hex::encode(key.sign(&msg).to_bytes())
}

#[tokio::test]
async fn deployed_mailboxes_keep_slots_and_cursors_across_witness_upgrade() -> Result<()> {
    const PUT: &str = "/v1/circle-mail/put";
    const READ: &str = "/v1/circle-mail/read";
    let dir = tempfile::tempdir()?;
    let reader = SigningKey::from_bytes(&[31; 32]);
    let writer = SigningKey::from_bytes(&[32; 32]);
    let author = hex::encode(reader.verifying_key().to_bytes());
    let slot = hex::encode(writer.verifying_key().to_bytes());
    let inbox = hex::encode(Sha256::digest(format!("MDT roster inbox\0{author}")));
    let mail = |revision: i64| {
        let ciphertext = "aZ_9-".repeat(20);
        let signature = signed(
            &writer,
            b"MDT encrypted slot\0",
            json!([inbox, slot, revision, ciphertext]),
        );
        json!({"inbox":inbox,"slot":slot,"revision":revision,"ciphertext":ciphertext,"signature":signature})
    };
    let read = |after: i64, issued: u64| {
        let signature = signed(
            &reader,
            b"MDT read roster inbox\0",
            json!([author, after, issued]),
        );
        json!({"author":author,"after":after,"issued":issued,"signature":signature})
    };
    {
        let db = Connection::open(dir.path().join("tracker.sqlite"))?;
        db.execute_batch("CREATE TABLE circle_mail(cursor INTEGER PRIMARY KEY AUTOINCREMENT, inbox TEXT NOT NULL, slot TEXT NOT NULL, revision INTEGER NOT NULL, data TEXT NOT NULL, UNIQUE(inbox,slot));
            CREATE INDEX mail_page ON circle_mail(inbox,cursor);")?;
        db.execute(
            "INSERT INTO circle_mail VALUES(41,?,?,1,?)",
            params![inbox, slot, mail(1).to_string()],
        )?;
    }
    let config = Config {
        content: false,
        media: false,
        witness: Some(WitnessConfig {
            community: "garden".into(),
            ..Default::default()
        }),
        ..Config::at(dir.path())
    };
    let server = Server::configured(config, None, Archive::local(&dir.path().join("archive"))?)?;
    server.startup().await?;
    let app = router(server, dir.path().join("web"));
    let t = mdt_core::now();
    assert_eq!(
        post(&app, READ, &read(0, t)).await?,
        json!([{"cursor":41,"envelope":mail(1)}])
    );
    for revision in [2, 2, 1] {
        post(&app, PUT, &mail(revision)).await?;
    }
    assert_eq!(
        post(&app, READ, &read(41, t)).await?,
        json!([{"cursor":42,"envelope":mail(2)}])
    );
    assert_eq!(post(&app, READ, &read(42, t)).await?, json!([]));

    let mut forged = read(0, t);
    forged["author"] = json!(slot);
    assert_eq!(
        request(&app, READ, &forged).await.status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        request(&app, READ, &read(0, t - 121)).await.status(),
        StatusCode::BAD_REQUEST
    );
    let mut altered = mail(3);
    altered["revision"] = json!(4);
    assert_eq!(
        request(&app, PUT, &altered).await.status(),
        StatusCode::BAD_REQUEST
    );
    assert!(
        mdt_core::proof::verify(&slot, &inbox, mail(2)["signature"].as_str().unwrap()).is_err()
    );
    Ok(())
}

#[tokio::test]
async fn drafts_and_call_permissions_survive_but_witness_only_nodes_disable_relays() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let server = Server::open(dir.path())?;
    let app = router(server, dir.path().join("web"));
    let draft = json!({"room":"a".repeat(64),"owner":"b".repeat(64),"action":"create","after":0,"event":"YWJj"});
    let response = request(&app, "/v1/drafts", &draft).await;
    assert_eq!(response.status(), StatusCode::OK);
    let csp = response.headers()["content-security-policy"].to_str()?;
    assert!(csp.contains("media-src 'self' blob:"));
    assert!(csp.contains("frame-src https://www.youtube-nocookie.com https://open.spotify.com https://platform.twitter.com https://player.vimeo.com;"));
    let sync = json!({"room":"a".repeat(64),"action":"sync","after":0});
    assert_eq!(
        post(&app, "/v1/drafts", &sync).await?["events"],
        json!(["YWJj"])
    );
    drop(app);

    let config = Config {
        content: false,
        media: false,
        witness: Some(WitnessConfig {
            community: "garden".into(),
            only: true,
            ..Default::default()
        }),
        ..Config::at(dir.path())
    };
    let server = Server::configured(config, None, Archive::local(&dir.path().join("archive"))?)?;
    let app = router(server, dir.path().join("web"));
    for path in ["/v1/drafts", "/v1/circle-mail/read", "/v1/circle-mail/put"] {
        assert_eq!(
            request(&app, path, &draft).await.status(),
            StatusCode::NOT_FOUND
        );
    }
    Ok(())
}
