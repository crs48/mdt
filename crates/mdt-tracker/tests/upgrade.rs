#![cfg(feature = "server")]

use anyhow::Result;
use axum::{body::Body, http::Request};
use http_body_util::BodyExt;
use mdt_tracker::{
    archive::Archive,
    config::Config,
    registry::Registry,
    server::{Server, router},
};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tower::ServiceExt;

#[tokio::test]
async fn deployed_links_stay_read_only_and_outside_hybrid_history() -> Result<()> {
    let root = tempfile::tempdir()?;
    let mut config: Config = toml::from_str(include_str!("../../../deploy/railway/official.toml"))?;
    config.data = root.path().into();
    config.validate()?;
    let open = || {
        Server::configured(
            config.clone(),
            None,
            Archive::local(&config.archive_path())?,
        )
    };
    assert!(
        open().is_err(),
        "Refuse to silently replace a missing volume"
    );
    let db = config.data.join("tracker.sqlite");
    drop(Registry::open(&db)?);
    let classic = config.data.join("archive");
    let id = "aa".repeat(32);
    let hash = hex::encode(Sha256::digest(b"photo"));
    let attachment = json!({"name":"photo.png", "hash":hash, "mime":"image/png", "size":5});
    let old = json!({"id":id,"metadata":{"format":"mdt.post.v1","attachments":[attachment]},"body":"Past","signature":"old"});
    let raw = old.to_string();
    let seed = Connection::open(&db)?;
    seed.execute(
        "INSERT INTO documents VALUES(?, 'old', 1, ?, ?)",
        params![id, raw, raw.len() as i64],
    )?;
    seed.execute(
        "INSERT INTO media VALUES(?,?)",
        params![hash, attachment.to_string()],
    )?;
    seed.execute("INSERT INTO document_media VALUES(?,?)", params![id, hash])?;
    // A deployed registry atomically retains the post and its verified ancestry.
    seed.execute(
        "INSERT INTO revision_nodes VALUES(?1, ?1, 'old', 'verified', '')",
        [&id],
    )?;
    drop(seed);
    std::fs::create_dir_all(classic.join("media"))?;
    std::fs::create_dir_all(classic.join("receipts"))?;
    std::fs::write(classic.join("media").join(&hash), b"photo")?;
    let receipt = classic.join("receipts").join(format!("{id}.json"));
    std::fs::write(&receipt, b"pre-upgrade receipt")?;
    let server = open()?;
    server.startup().await?;
    assert!(!server.archive.has_receipts().await?);
    assert!(server.registry.document(&id).is_err());
    assert_eq!(server.witness.as_ref().unwrap().scope.community, "mdt");
    let app = router(server, root.path().join("web"));
    let get = |path: String| {
        app.clone()
            .oneshot(Request::get(path).body(Body::empty()).unwrap())
    };
    let post = get(format!("/v1/posts/{id}")).await?;
    assert_eq!(post.status(), 200);
    assert_eq!(
        serde_json::from_slice::<Value>(&post.into_body().collect().await?.to_bytes())?,
        old
    );
    let media = get(format!("/v1/media/{hash}")).await?;
    assert_eq!(media.status(), 200);
    assert_eq!(
        media.into_body().collect().await?.to_bytes().as_ref(),
        b"photo"
    );
    assert_eq!(std::fs::read(&receipt)?, b"pre-upgrade receipt");
    let fresh: Config = toml::from_str(include_str!("../../../deploy/railway/community.toml"))?;
    fresh.validate()?;
    assert!(!fresh.preserve_classic && fresh.content && !fresh.media);
    Ok(())
}
