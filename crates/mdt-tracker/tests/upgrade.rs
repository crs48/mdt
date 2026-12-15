#![cfg(feature = "server")]

use anyhow::Result;
use axum::{body::Body, http::Request};
use http_body_util::BodyExt;
use mdt_core::{Document, Identity, proof};
use mdt_tracker::{
    archive::Archive,
    config::Config,
    protocol::PublicPost,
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
    // The deployed schema predates per-document attachment size and MIME
    // claims. Opening it must rebuild those claims from the original posts.
    seed.execute_batch(
        "DROP TABLE public_attachments;
         CREATE TABLE media(hash TEXT PRIMARY KEY,manifest TEXT NOT NULL);
         CREATE TABLE document_media(post_id TEXT NOT NULL,hash TEXT NOT NULL,PRIMARY KEY(post_id,hash));"
    )?;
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
    let v4 = config.data.join("archive-v4");
    std::fs::create_dir_all(v4.join("media"))?;
    std::fs::create_dir_all(v4.join("receipts"))?;
    let previous = v4.join("receipts").join(format!("{id}.json"));
    std::fs::write(&previous, b"v4 receipt")?;
    assert_eq!(config.archive_path(), config.data.join("archive-v5"));
    let server = open()?;
    server.startup().await?;
    assert!(!server.archive.has_receipts().await?);
    assert_eq!(server.replay().await?, 0);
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
    // The declared PNG is plain text. Classic reads get the same MIME
    // detection as hybrid objects and may only return it as a download.
    assert_eq!(media.headers()["content-type"], "application/octet-stream");
    assert_eq!(media.headers()["content-disposition"], "attachment");
    assert_eq!(
        media.into_body().collect().await?.to_bytes().as_ref(),
        b"photo"
    );
    // Missing v5 and v4 objects use the original archive. A corrupt v4
    // object must stop the search even when an older intact copy exists.
    let v4_media = v4.join("media").join(&hash);
    std::fs::write(&v4_media, b"other")?;
    assert!(
        !get(format!("/v1/media/{hash}"))
            .await?
            .status()
            .is_success()
    );
    std::fs::write(&v4_media, b"photo")?;
    std::fs::remove_file(classic.join("media").join(&hash))?;
    let media = get(format!("/v1/media/{hash}")).await?;
    assert_eq!(media.status(), 200);
    assert_eq!(
        media.into_body().collect().await?.to_bytes().as_ref(),
        b"photo"
    );
    let media_dir = config.archive_path().join("media");
    std::fs::create_dir_all(&media_dir)?;
    std::fs::write(media_dir.join(&hash), b"other")?;
    assert!(
        !get(format!("/v1/media/{hash}"))
            .await?
            .status()
            .is_success()
    );
    assert_eq!(std::fs::read(&receipt)?, b"pre-upgrade receipt");
    assert_eq!(std::fs::read(&previous)?, b"v4 receipt");
    let fresh: Config = toml::from_str(include_str!("../../../deploy/railway/community.toml"))?;
    fresh.validate()?;
    assert!(!fresh.preserve_classic && fresh.content && !fresh.media);
    Ok(())
}

#[tokio::test]
async fn hybrid_replay_cannot_promote_classic_ancestry_or_bypass_a_withdrawal() -> Result<()> {
    let root = tempfile::tempdir()?;
    let config = Config {
        preserve_classic: true,
        ..Config::at(root.path())
    };
    let db = root.path().join("tracker.sqlite");
    drop(Registry::open(&db)?);
    let author = "cc".repeat(32);
    let classic = "aa".repeat(32);
    let withdrawal = "bb".repeat(32);
    let seed = Connection::open(&db)?;
    for (id, format, status) in [
        (&classic, "mdt.post.v2", "verified"),
        (&withdrawal, "mdt.withdrawal.v1", "withdrawal"),
    ] {
        let mut metadata = json!({
            "format": format, "author": author, "name": "Classic", "created_at": 1,
            "nonce": "11".repeat(16), "reply_to": null, "source": null, "attachments": []
        });
        if id == &withdrawal {
            metadata["withdrawal"] = json!({"root": classic, "scope": "post"});
        }
        let raw = json!({"id":id,"metadata":metadata,"body":"Classic","signature":"00".repeat(64)})
            .to_string();
        seed.execute(
            "INSERT INTO documents VALUES(?, ?, 1, ?, ?)",
            params![id, author, raw, raw.len() as i64],
        )?;
        seed.execute(
            "INSERT INTO revision_nodes VALUES(?, ?, ?, ?, '')",
            params![id, classic, author, status],
        )?;
    }
    let open = || {
        Server::configured(
            config.clone(),
            None,
            Archive::local(&config.archive_path())?,
        )
    };
    let server = open()?;

    // A validly signed v5 document can name any ID. An old root is outside
    // the typed history, just like any other unavailable parent.
    let key = Identity::generate();
    let original = Document::create(&key, "Test", "Original".into(), None, None)?;
    let revision = Document::create_revision(
        &key,
        "Test",
        "Changed".into(),
        &original,
        vec![original.id.clone()],
        vec![],
    )?;
    let file = revision
        .canonical_markdown()?
        .replace(&original.id, &classic);
    let id = hex::encode(Sha256::digest(file.as_bytes()));
    let revision = Document::from_parts(&file, proof::sign(&key, &[id])?.remove(0))?;
    server
        .archive
        .accept(PublicPost::create(&key, revision.clone())?)
        .await?;
    assert!(
        server
            .startup()
            .await
            .unwrap_err()
            .to_string()
            .contains("replay")
    );
    assert_eq!(server.replay().await?, 1);
    server.startup().await?;
    assert_eq!(server.registry.document(&revision.id)?, revision);
    assert!(server.registry.search(Default::default())?.posts.is_empty());
    let status: String = seed.query_row(
        "SELECT status FROM revision_nodes WHERE id=?",
        [&revision.id],
        |row| row.get(0),
    )?;
    assert_eq!(status, "pending");

    let response = router(server, root.path().join("web"))
        .oneshot(Request::get(format!("/v1/posts/{classic}")).body(Body::empty())?)
        .await?;
    assert!(response.status().is_client_error());
    seed.execute("DELETE FROM revision_nodes WHERE id=?", [&withdrawal])?;
    let error = open()
        .err()
        .expect("An incomplete classic index must fail closed");
    assert!(
        error
            .to_string()
            .contains("Incomplete classic revision index")
    );
    Ok(())
}

#[tokio::test]
async fn sealed_classic_records_stay_on_the_read_only_viewer_path() -> Result<()> {
    let root = tempfile::tempdir()?;
    let config = Config {
        preserve_classic: true,
        ..Config::at(root.path())
    };
    let path = root.path().join("tracker.sqlite");
    drop(Registry::open(&path)?);
    let seed = Connection::open(path)?;
    let author = "15".repeat(32);
    // The previous sealed format deserializes as a current document. The
    // registry must isolate records by format before typed reads and search.
    let mut records = vec![];
    for (id, format, status) in [
        ("11".repeat(32), "mdt.post.v3", "verified"),
        ("44".repeat(32), "mdt.post.v4", "verified"),
        ("22".repeat(32), "mdt.withdrawal.v2", "withdrawal"),
    ] {
        let mut metadata = json!({
            "format": format, "author": author, "name": "Classic", "created_at": 1,
            "nonce": "11".repeat(16), "attachments": []
        });
        let mut root_id = id.clone();
        if status == "withdrawal" {
            root_id = "33".repeat(32);
            metadata["withdrawal"] = json!({"root":root_id,"scope":"post"});
        }
        let record = json!({"id":id,"metadata":metadata,"body":"Archived","signature":"00".repeat(64),"header":"[metadata]\n"});
        let raw = record.to_string();
        seed.execute(
            "INSERT INTO documents VALUES(?, ?, 1, ?, ?)",
            params![id, author, raw, raw.len() as i64],
        )?;
        seed.execute(
            "INSERT INTO revision_nodes VALUES(?, ?, ?, ?, '')",
            params![id, root_id, author, status],
        )?;
        records.push((id, record));
    }
    let server = Server::configured(
        config.clone(),
        None,
        Archive::local(&config.archive_path())?,
    )?;
    server.startup().await?;
    assert_eq!(server.registry.document_count()?, 0);
    assert!(server.registry.search(Default::default())?.posts.is_empty());
    let app = router(server.clone(), root.path().join("web"));
    for (id, record) in records {
        assert!(server.registry.document(&id).is_err());
        let response = app
            .clone()
            .oneshot(Request::get(format!("/v1/posts/{id}")).body(Body::empty())?)
            .await?;
        assert_eq!(response.status(), 200);
        assert_eq!(
            serde_json::from_slice::<Value>(&response.into_body().collect().await?.to_bytes())?,
            record
        );
    }
    Ok(())
}
