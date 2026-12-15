#![cfg(feature = "server")]

use anyhow::Result;
use mdt_core::{Document, Identity, Source, Store, now};
use mdt_tracker::{
    archive::Archive,
    config::{Config, WitnessConfig},
    server::{Server, router},
    witness::{
        Checkpoint, Endpoint, Policy, Receipt, Submission, gossip::Witness, local, tree,
        witnessed_at,
    },
};
use std::{path::Path, sync::Arc, time::Duration};

fn single(post: &Document, signer: &Identity, time: u64) -> Result<Receipt> {
    let root = tree::leaf(&post.id, &post.metadata.author, time)?;
    Ok(Receipt {
        checkpoint: Checkpoint::sign(signer, "garden", 1, hex::encode(root), time)?,
        post_id: post.id.clone(),
        author: post.metadata.author.clone(),
        observed_at: time,
        index: 0,
        path: vec![],
    })
}

#[test]
fn one_dishonest_clock_cannot_backdate_a_quorum() -> Result<()> {
    let author = Identity::generate();
    let doc = Document::create(&author, "A", "Published".into(), None, None)?;
    let signers = [
        Identity::generate(),
        Identity::generate(),
        Identity::generate(),
    ];
    let mut policy = Policy {
        community: "garden".into(),
        witnesses: signers
            .iter()
            .enumerate()
            .map(|(i, s)| Endpoint {
                origin: format!("https://w{i}.example.com"),
                key: s.public_key(),
            })
            .collect(),
    };
    let t = now();
    let early = single(&doc, &signers[0], 1)?;
    let a = single(&doc, &signers[1], t)?;
    let b = single(&doc, &signers[2], t + 1)?;
    let evidence = [b.clone(), early.clone(), a.clone()];
    let time = |v: &[Receipt]| witnessed_at(&doc, &policy, v, t + 2);
    assert_eq!(time(&[])?, None);
    assert_eq!(time(std::slice::from_ref(&early))?, None);
    assert!(time(&[early.clone(), early]).is_err());
    assert_eq!(time(&[a.clone(), b.clone()])?, Some(t + 1));
    assert_eq!(time(&evidence)?, Some(t));
    assert!(time(&[a.clone(), single(&doc, &Identity::generate(), t)?]).is_err());
    let mut malformed = b.clone();
    malformed.observed_at = 12;
    assert!(time(&[a.clone(), malformed]).is_err());
    let mut unsigned = a.clone();
    unsigned.checkpoint.signature = signers[1].sign(b"classical");
    assert!(time(&[b.clone(), unsigned]).is_err());
    assert!(time(&[single(&doc, &signers[1], t + 300)?]).is_err());
    let own = single(&doc, &author, t)?;
    assert!(own.verify(&doc, &author.public_key(), "garden", t).is_err());
    let other = Document::create(&author, "A", "Edited".into(), None, None)?;
    assert!(witnessed_at(&other, &policy, &evidence, t + 2).is_err());
    policy.community = "other".into();
    assert!(witnessed_at(&doc, &policy, &evidence, t + 2).is_err());
    policy.witnesses[1].origin = format!("{}/", policy.witnesses[0].origin);
    assert!(policy.validate().is_err());
    Ok(())
}

async fn serve(
    root: &Path,
    scope: WitnessConfig,
) -> Result<(Endpoint, Arc<Server>, tokio::task::JoinHandle<()>)> {
    let config = Config {
        content: false,
        media: false,
        witness: Some(scope),
        ..Config::at(root)
    };
    let state = Server::configured(config, None, Archive::local(&root.join("archive"))?)?;
    state.startup().await?;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let origin = format!("http://{}", listener.local_addr()?);
    let key = state.witness.as_ref().unwrap().log.key();
    let app = router(state.clone(), root.join("web"));
    let task = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    Ok((Endpoint { origin, key }, state, task))
}

#[tokio::test]
async fn public_community_observation_survives_compaction_and_witness_outage() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::open(&dir.path().join("author"))?;
    let old = store
        .import_source_with_media(
            "Historical #garden".into(),
            Source {
                platform: "x".into(),
                account: "A".into(),
                post_id: "post".into(),
                created_at: "2000-01-01".into(),
                url: "https://example.com/post".into(),
            },
            vec![],
            946684800,
        )?
        .unwrap();
    let scope = WitnessConfig {
        community: "garden".into(),
        interval_secs: 1,
        only: true,
        authors: [store.identity().public_key()].into(),
        required_tag: Some("garden".into()),
        ..Default::default()
    };
    let (a, one, server1) = serve(&dir.path().join("a"), scope.clone()).await?;
    let (b, two, server2) = serve(&dir.path().join("b"), scope.clone()).await?;
    let (c, _, server3) = serve(
        &dir.path().join("c"),
        WitnessConfig {
            authors: [Identity::generate().public_key()].into(),
            ..scope.clone()
        },
    )
    .await?;
    let policy = Policy {
        community: "garden".into(),
        witnesses: vec![a.clone(), b.clone(), c],
    };
    assert!(local::check(&store, &policy, &old.id, true).await.is_err());
    assert!(local::check(&store, &policy, &old.id, false).await.is_err());
    store.make_public(&old.id)?;
    let excluded = store.publish("Post #gardening".into(), None)?;
    let rejected = local::check(&store, &policy, &excluded.id, true).await?;
    assert!(rejected.observations.iter().all(|o| o.error.is_some()));
    let client = reqwest::Client::builder().no_proxy().build()?;
    let url = format!("{}/v1/witness", a.origin);
    let info = client
        .get(format!("{}/v1/info", a.origin))
        .send()
        .await?
        .json::<serde_json::Value>()
        .await?;
    assert_eq!(info["witness"]["only"], true);
    assert_eq!(info["witness"]["key"], a.key);
    assert_eq!(info["witness"]["members_only"], true);
    assert!(info["witness"].get("authors").is_none());
    let web = dir.path().join("a/web");
    std::fs::create_dir_all(&web)?;
    std::fs::write(web.join("index.html"), "General tracker web UI")?;
    for (route, status) in [
        ("index.html", 404),
        ("health", 200),
        ("ready", 200),
        ("metrics", 200),
    ] {
        let response = client.get(format!("{}/{route}", a.origin)).send().await?;
        assert_eq!(response.status(), status);
    }
    for route in ["posts", "announce", "search"] {
        let response = client
            .post(format!("{}/v1/{route}", a.origin))
            .send()
            .await?;
        assert_eq!(response.status(), 404);
    }
    let request = Submission::create(store.identity(), old.clone(), "garden", &a.key)?;
    let mut wrong = request.clone();
    wrong.community = "other".into();
    assert!(
        client
            .post(&url)
            .json(&wrong)
            .send()
            .await?
            .status()
            .is_client_error()
    );
    wrong = request.clone();
    wrong.post.body = "Changed #garden".into();
    assert!(
        client
            .post(&url)
            .json(&wrong)
            .send()
            .await?
            .status()
            .is_client_error()
    );
    assert!(
        client
            .post(format!("{}/v1/witness", b.origin))
            .json(&request)
            .send()
            .await?
            .status()
            .is_client_error()
    );
    let start = now();
    let report = local::check(&store, &policy, &old.id, true).await?;
    assert!(report.observations[2].error.is_some());
    assert!(report.observations[..2].iter().all(|o| o.error.is_none()));
    tokio::time::sleep(Duration::from_millis(1100)).await;
    let report = local::check(&store, &policy, &old.id, false).await?;
    assert_eq!(report.receipts.len(), 2);
    assert!(report.witnessed_at.unwrap() >= start);
    assert_eq!(report.created_at, 946684800);
    let first = report
        .receipts
        .iter()
        .find(|r| r.checkpoint.witness == a.key)
        .unwrap();
    let receipts_url = format!("{url}/receipts/{}", old.id);
    let full = client
        .get(&receipts_url)
        .send()
        .await?
        .error_for_status()?
        .json::<serde_json::Value>()
        .await?;
    assert_eq!(full, serde_json::to_value(first)?);
    let known_root = &first.checkpoint.root;
    let mut compact_wire = full.clone();
    compact_wire["checkpoint"] = serde_json::json!(known_root);
    for (root, expected) in [(known_root.clone(), compact_wire), ("00".repeat(32), full)] {
        let wire = client
            .get(&receipts_url)
            .header("mdt-witness-root", root)
            .send()
            .await?
            .error_for_status()?
            .json::<serde_json::Value>()
            .await?;
        assert_eq!(wire, expected);
    }
    // A matching root must round-trip online, without silently falling back
    // to the previously stored receipt after a decoding error.
    let refreshed = local::check(&store, &policy, &old.id, false).await?;
    assert!(
        refreshed.observations[..2]
            .iter()
            .all(|o| o.error.is_none() && !o.cached)
    );
    assert_eq!(refreshed.receipts, report.receipts);
    let monitor = Witness::open(
        &dir.path().join("monitor"),
        &WitnessConfig {
            peers: vec![a.clone(), b.clone()],
            ..scope.clone()
        },
    )?;
    monitor.exchange().await?;
    assert_eq!(monitor.heads(now())?.len(), 2);
    assert_eq!(store.compact_proofs()?, 2);
    let compact = store.get(&old.id)?.unwrap();
    assert_ne!(old.signature, compact.signature);
    assert_eq!(
        witnessed_at(&compact, &policy, &report.receipts, now())?,
        report.witnessed_at
    );
    let next = store.publish("Second #garden".into(), None)?;
    local::check(&store, &policy, &next.id, true).await?;
    tokio::time::sleep(Duration::from_millis(1100)).await;
    assert!(
        local::check(&store, &policy, &next.id, false)
            .await?
            .witnessed_at
            .is_some()
    );
    monitor.exchange().await?;
    assert!(monitor.heads(now())?.iter().all(|cp| cp.size == 2));
    let updated = client
        .get(&receipts_url)
        .header("mdt-witness-root", known_root.as_str())
        .send()
        .await?
        .error_for_status()?
        .json::<Receipt>()
        .await?;
    assert_eq!(updated.checkpoint.size, 2);
    assert_ne!(&updated.checkpoint.root, known_root);
    updated.verify(&compact, &a.key, &policy.community, now())?;
    for state in [one, two] {
        assert!(!state.archive.has_receipts().await?);
        assert_eq!(
            state
                .witness
                .as_ref()
                .unwrap()
                .log
                .head(now())?
                .unwrap()
                .size,
            2
        );
    }
    for server in [server1, server2, server3] {
        server.abort();
    }
    let offline = local::offline(&store, &policy, &old.id)?;
    assert_eq!(offline.witnessed_at, report.witnessed_at);
    let exported: Vec<Receipt> = serde_json::from_slice(&serde_json::to_vec(&offline.receipts)?)?;
    assert_eq!(exported.len(), 2);
    assert_eq!(
        witnessed_at(&compact, &policy, &exported, now())?,
        report.witnessed_at
    );
    assert_eq!(
        local::check(&store, &policy, &old.id, false)
            .await?
            .witnessed_at,
        report.witnessed_at
    );
    store.withdraw(&old.id, "".into())?;
    assert!(local::check(&store, &policy, &old.id, true).await.is_err());
    Ok(())
}

#[tokio::test]
async fn conflicting_signed_peer_checkpoint_is_detected_across_restart() -> Result<()> {
    use axum::{Json, Router, routing::get};
    let dir = tempfile::tempdir()?;
    let key = Identity::generate();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let peer = Endpoint {
        origin: format!("http://{}", listener.local_addr()?),
        key: key.public_key(),
    };
    let scope = WitnessConfig {
        community: "garden".into(),
        peers: vec![peer],
        ..Default::default()
    };
    let head = Checkpoint::sign(&key, "garden", 1, "11".repeat(32), now())?;
    let shared = Arc::new(std::sync::Mutex::new(head.clone()));
    let view = shared.clone();
    let app = Router::new().route(
        "/v1/witness/heads",
        get(move || async move { Json(vec![view.lock().unwrap().clone()]) }),
    );
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let watcher = Witness::open(dir.path(), &scope)?;
    watcher.exchange().await?;
    drop(watcher);
    *shared.lock().unwrap() = Checkpoint::sign(&key, "garden", 1, "22".repeat(32), now())?;
    let watcher = Witness::open(dir.path(), &scope)?;
    assert!(
        watcher
            .exchange()
            .await
            .unwrap_err()
            .to_string()
            .contains("conflicting roots")
    );
    assert_eq!(watcher.heads(now())?, vec![head]);
    server.abort();
    Ok(())
}

#[test]
fn sample_witness_configuration_is_scoped_and_bounded() -> Result<()> {
    let mut config: Config = toml::from_str(include_str!("../../../deploy/witness/tracker.toml"))?;
    config.validate()?;
    assert!(!config.media && !config.content && config.witness.as_ref().unwrap().only);
    config.witness.as_mut().unwrap().max_entries = 0;
    assert!(config.validate().is_err());
    config.witness.as_mut().unwrap().max_entries = 10;
    config.witness.as_mut().unwrap().community = "nested/path".into();
    assert!(config.validate().is_err());
    assert!(Config::default().witness.is_none());
    Ok(())
}
