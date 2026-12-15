#![cfg(feature = "server")]

use anyhow::Result;
use axum::{Json, Router, routing::get};
use mdt_core::{Document, Identity, Store};
use mdt_tracker::{
    archive::Archive,
    client::Client,
    communities::{discover, list, publish, refresh, subscribe, unsubscribe},
    config::{Config, WitnessConfig},
    protocol::PublicPost,
    server::{Server, router},
    witness::Submission,
};
use serde_json::{Value, json};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

async fn serve(app: Router) -> Result<(String, tokio::task::JoinHandle<()>)> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let origin = format!("http://{}", listener.local_addr()?);
    let task = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    Ok((origin, task))
}

#[tokio::test]
async fn directory_is_opt_in_and_pins_survive_reopening() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let public_key = Identity::generate().public_key();
    let curated = format!(
        r#"
        [[communities]]
        origin = "https://studio.example.com"
        community = "ink"
        key = "{public_key}"
        description = "Sketchbook"
    "#
    );
    let mut config: Config = toml::from_str(&curated)?;
    config.data = root.join("tracker");
    config.witness = Some(WitnessConfig {
        community: "garden".into(),
        only: true,
        required_tag: Some("garden".into()),
        authors: [Identity::generate().public_key()].into(),
        ..Default::default()
    });
    config.validate()?;
    for invalid in [
        curated.repeat(2),
        curated.replace("https://studio.example.com", "https://127.0.0.1"),
        curated.replace("ink", "../ink"),
        curated.replace(&public_key, "invalid-key"),
    ] {
        assert!(toml::from_str::<Config>(&invalid)?.validate().is_err());
    }
    let state = Server::configured(config, None, Archive::local(&root.join("archive"))?)?;
    let key = state.witness.as_ref().unwrap().log.key();
    let (origin, task) = serve(router(state, root.join("web"))).await?;
    let profile = root.join("profile");
    let store = Store::open(&profile)?;
    let hints = discover(&origin).await?;
    assert_eq!(hints.len(), 2);
    assert_eq!(hints[0].key, key);
    assert_eq!(hints[0].origin, origin);
    assert_eq!(hints[0].required_tag.as_deref(), Some("garden"));
    assert!(hints[0].members_only && !hints[0].content);
    assert_eq!(hints[1].description, "Sketchbook");
    assert!(
        subscribe(&store, &origin, "garden", &public_key)
            .await
            .is_err()
    );
    assert!(list(&store)?.is_empty());
    subscribe(&store, &origin, "garden", &key).await?;
    subscribe(&store, &format!("{origin}/"), "garden", &key).await?;
    drop(store);
    let reopened = Store::open(&profile)?;
    assert_eq!(list(&reopened)?, hints[..1]);
    assert!(
        refresh(&reopened, &origin, "garden")
            .await?
            .posts
            .is_empty()
    );
    task.abort();
    assert!(unsubscribe(&reopened, &origin, "garden")?);
    assert!(!unsubscribe(&reopened, &origin, "garden")?);
    assert!(list(&reopened)?.is_empty());
    Ok(())
}

#[tokio::test]
async fn pin_change_and_unsigned_page_cannot_replace_a_subscription() -> Result<()> {
    let root = tempfile::tempdir()?;
    let store = Store::open(root.path())?;
    let key = Identity::generate().public_key();
    let directory = Arc::new(Mutex::new(
        json!([{"community":"garden", "key":key,"content":true}]),
    ));
    let view = directory.clone();
    let app = Router::new()
        .route(
            "/v1/communities",
            get(move || async move { Json(view.lock().unwrap().clone()) }),
        )
        .route(
            "/v1/communities/garden/posts",
            get(|| async { Json(json!([{"post":{},"receipt":null}])) }),
        );
    let (origin, task) = serve(app).await?;
    subscribe(&store, &origin, "garden", &key).await?;
    assert!(refresh(&store, &origin, "garden").await.is_err());
    let post = store.publish("Public #garden".into(), None)?;
    directory.lock().unwrap()[0]["content"] = json!(false);
    let error = publish(&store, &origin, "garden", &post.id)
        .await
        .unwrap_err();
    assert!(error.to_string().contains("scope changed"));
    directory.lock().unwrap()[0]["content"] = json!(true);
    let replacement = Identity::generate().public_key();
    directory.lock().unwrap()[0]["key"] = json!(replacement);
    let error = refresh(&store, &origin, "garden").await.unwrap_err();
    assert!(error.to_string().contains("key changed"));
    let error = publish(&store, &origin, "garden", &post.id)
        .await
        .unwrap_err();
    assert!(error.to_string().contains("key changed"));
    assert!(
        subscribe(&store, &origin, "garden", &replacement)
            .await
            .is_err()
    );
    assert_eq!(list(&store)?[0].key, key);
    assert!(unsubscribe(&store, &origin, "garden")?);
    subscribe(&store, &origin, "garden", &replacement).await?;
    assert_eq!(list(&store)?[0].key, replacement);
    task.abort();
    Ok(())
}

#[tokio::test]
async fn preview_requires_public_custody_and_pinned_receipts_and_does_not_import() -> Result<()> {
    let root = tempfile::tempdir()?;
    let writer = Store::open(&root.path().join("writer"))?;
    let reader = Store::open(&root.path().join("reader"))?;
    let state = Server::configured(
        Config {
            witness: Some(WitnessConfig {
                community: "garden".into(),
                interval_secs: 1,
                required_tag: Some("garden".into()),
                ..Default::default()
            }),
            ..Config::at(&root.path().join("tracker"))
        },
        None,
        Archive::local(&root.path().join("archive"))?,
    )?;
    state.startup().await?;
    let key = state.witness.as_ref().unwrap().log.key();
    let (origin, task) = serve(router(state, root.path().join("web"))).await?;
    let client = Client::anonymous(&origin)?;
    let http = reqwest::Client::builder().no_proxy().build()?;
    let first = writer.publish("One #garden".into(), None)?;
    let second = writer.publish("Two #garden".into(), None)?;
    let cached = writer.publish("Cache only #garden".into(), None)?;
    let witnessed = writer.publish("Receipt only #garden".into(), None)?;
    let author = writer.identity();
    subscribe(&writer, &origin, "garden", &key).await?;
    for doc in [&first, &second] {
        let result = publish(&writer, &origin, "garden", &doc.id).await?;
        assert_eq!(result.post_id, doc.id);
        assert!(result.submitted && result.cached && result.error.is_none());
    }
    client
        .cache_post(&PublicPost::create(author, cached)?)
        .await?;
    http.post(format!("{origin}/v1/witness"))
        .json(&Submission::create(author, witnessed, "garden", &key)?)
        .send()
        .await?
        .error_for_status()?;
    subscribe(&reader, &origin, "garden", &key).await?;
    tokio::time::sleep(Duration::from_millis(1100)).await;
    let wire: Vec<Value> = http
        .get(format!("{origin}/v1/communities/garden/posts"))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    assert_eq!(wire.len(), 2);
    assert!(wire[0]["receipt"]["checkpoint"]["signature"].is_string());
    assert_eq!(
        wire[1]["receipt"]["checkpoint"],
        wire[0]["receipt"]["checkpoint"]["root"]
    );
    let feed = refresh(&reader, &origin, "garden").await?;
    assert_eq!(feed.posts, vec![second.clone(), first.clone()]);
    assert!(reader.get(&first.id)?.is_none());
    let (withdrawal, _) = writer.withdraw(&first.id, "".into())?;
    client
        .cache_post(&PublicPost::create(author, withdrawal)?)
        .await?;
    assert_eq!(
        refresh(&reader, &origin, "garden").await?.posts,
        vec![second]
    );
    reader.block(&author.public_key())?;
    assert!(refresh(&reader, &origin, "garden").await?.posts.is_empty());
    task.abort();
    Ok(())
}

#[tokio::test]
async fn publication_requires_approval_and_admission_and_skips_witness_only_cache() -> Result<()> {
    let root = tempfile::tempdir()?;
    let writer = Store::open(&root.path().join("writer"))?;
    let outsider = Store::open(&root.path().join("outsider"))?;
    let state = Server::configured(
        Config {
            content: false,
            media: false,
            witness: Some(WitnessConfig {
                community: "garden".into(),
                required_tag: Some("garden".into()),
                only: true,
                authors: [writer.identity().public_key()].into(),
                ..Default::default()
            }),
            ..Config::at(&root.path().join("tracker"))
        },
        None,
        Archive::local(&root.path().join("archive"))?,
    )?;
    state.startup().await?;
    let log = &state.witness.as_ref().unwrap().log;
    let key = log.key();
    let (origin, task) = serve(router(state.clone(), root.path().join("web"))).await?;
    let post = writer.publish("One #garden".into(), None)?;
    assert!(publish(&writer, &origin, "garden", &post.id).await.is_err());
    subscribe(&writer, &origin, "garden", &key).await?;
    subscribe(&outsider, &origin, "garden", &key).await?;
    let private = Document::create(
        writer.identity(),
        "writer",
        "Private #garden".into(),
        None,
        None,
    )?;
    writer.import_document(&private.to_markdown()?)?;
    let foreign = outsider.publish("Other #garden".into(), None)?;
    writer.receive_public(&foreign)?;
    let wrong_tag = writer.publish("Other #gardens".into(), None)?;
    let gone = writer.publish("Withdrawn #garden".into(), None)?;
    writer.withdraw(&gone.id, "".into())?;
    for doc in [&private, &foreign, &wrong_tag, &gone] {
        assert!(publish(&writer, &origin, "garden", &doc.id).await.is_err());
    }
    assert!(
        publish(&outsider, &origin, "garden", &foreign.id)
            .await
            .is_err()
    );
    assert_eq!(log.usage()?.0, 0);
    let result = publish(&writer, &origin, "garden", &post.id).await?;
    assert!(result.submitted && !result.cached && result.error.is_none());
    assert_eq!(log.usage()?.0, 1);
    assert!(state.registry.document(&post.id).is_err());
    assert!(!state.archive.has_receipts().await?);
    task.abort();
    Ok(())
}

#[tokio::test]
async fn cache_failure_preserves_the_single_submission_without_claiming_quorum() -> Result<()> {
    use axum::{http::StatusCode, routing::post};
    let root = tempfile::tempdir()?;
    let writer = Store::open(root.path())?;
    let key = Identity::generate().public_key();
    let directory = json!([{"community":"garden","key":key,"content":true}]);
    let target = key.clone();
    let grants = Arc::new(Mutex::new(vec![]));
    let recorded = grants.clone();
    let app = Router::new()
        .route(
            "/v1/communities",
            get(move || async move { Json(directory) }),
        )
        .route(
            "/v1/witness",
            post(move |Json(request): Json<Submission>| async move {
                request.verify(&target, "garden", mdt_core::now()).unwrap();
                Json(json!({"observed_at":mdt_core::now()}))
            }),
        )
        .route(
            "/v1/posts",
            post(move |Json(request): Json<PublicPost>| async move {
                request.verify(mdt_core::now()).unwrap();
                recorded.lock().unwrap().push(request.post.id);
                StatusCode::SERVICE_UNAVAILABLE
            }),
        );
    let (origin, task) = serve(app).await?;
    subscribe(&writer, &origin, "garden", &key).await?;
    let doc = writer.publish("One #garden".into(), None)?;
    let result = publish(&writer, &origin, "garden", &doc.id).await?;
    assert!(result.submitted && !result.cached);
    assert!(
        result
            .error
            .as_ref()
            .unwrap()
            .contains("Public cache unconfirmed")
    );
    assert!(serde_json::to_value(result)?.get("witnessed_at").is_none());
    assert_eq!(*grants.lock().unwrap(), vec![doc.id]);
    task.abort();
    Ok(())
}
