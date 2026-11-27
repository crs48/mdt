use mdt_api::{Host, Request, onboarding::Provider};
use mdt_core::Store;
use mdt_social::{Social, service::Settings};
use std::{path::Path, sync::Arc, time::Duration};

fn host(root: &Path, settings: Option<Settings>) -> Arc<Host> {
    let store = Arc::new(Store::open(root).unwrap());
    if let Some(settings) = settings {
        mdt_core::settings::save(root, "social", &settings).unwrap();
    }
    let social = Arc::new(Social::open(store.clone(), Arc::new(|_| {})).unwrap());
    Arc::new(Host::new(store, social, true).unwrap())
}
fn publication() -> Settings {
    Settings {
        substack: Some(mdt_social::substack::Publication {
            url: "https://127.0.0.1".into(),
            // Deliberately invalid: exercises retry without contacting a provider.
            feed_url: "https://127.0.0.1/feed".into(),
            title: "An independent publication".into(),
            connected_at: 1,
        }),
        ..Default::default()
    }
}

#[tokio::test]
async fn setup_rejects_unconnected_accounts_without_enabling_discovery() {
    let root = tempfile::tempdir().unwrap();
    let app = host(root.path(), None);
    for provider in [
        None,
        Some(Provider::Bluesky),
        Some(Provider::X),
        Some(Provider::Substack),
    ] {
        assert!(
            app.call(Request::OnboardingComplete {
                provider,
                join_network: true,
                import_history: true,
            })
            .await
            .is_err()
        );
        assert!(!app.discovery.config().unwrap().enabled);
        assert_eq!(
            app.call(Request::OnboardingStatus).await.unwrap()["setup"]["completed"],
            false
        );
    }
}

#[tokio::test]
async fn local_setup_survives_restart_without_network_or_imports() {
    let root = tempfile::tempdir().unwrap();
    let app = host(root.path(), None);
    let author = app.store.identity().public_key();
    let result = app
        .call(Request::OnboardingComplete {
            provider: None,
            join_network: false,
            import_history: false,
        })
        .await
        .unwrap();
    assert_eq!(result["setup"]["completed"], true);
    assert_eq!(result["setup"]["imports"], "not_requested");
    drop(app);
    let app = host(root.path(), None);
    assert_eq!(app.store.identity().public_key(), author);
    assert_eq!(
        app.call(Request::OnboardingStatus).await.unwrap()["setup"],
        result["setup"]
    );
    assert!(!app.discovery.config().unwrap().enabled);
}

#[tokio::test]
async fn joining_is_fast_idempotent_and_does_not_claim_substack_identity() {
    let root = tempfile::tempdir().unwrap();
    let app = host(root.path(), Some(publication()));
    // Choosing local mode first must not strand the user there permanently.
    app.call(Request::OnboardingComplete {
        provider: None,
        join_network: false,
        import_history: false,
    })
    .await
    .unwrap();
    let request = || Request::OnboardingComplete {
        provider: Some(Provider::Substack),
        join_network: true,
        import_history: true,
    };
    let result = tokio::time::timeout(Duration::from_secs(1), app.call(request()))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(result["setup"]["imports"], "queued");
    assert_eq!(result["network"]["config"]["enabled"], true);
    assert_eq!(
        result["social"]["settings"]["accounts"],
        serde_json::json!({})
    );
    assert_eq!(app.store.name().unwrap(), "An independent publication");
    app.store.set_setting("name", "My chosen name").unwrap();
    app.call(request()).await.unwrap();
    assert_eq!(app.store.name().unwrap(), "My chosen name");
    assert_eq!(app.store.feed(None, false, None).unwrap().posts.len(), 0);
}

#[tokio::test]
async fn background_import_failure_is_durable_and_retryable_over_agent_bridge() {
    let root = tempfile::tempdir().unwrap();
    let app = host(root.path(), Some(publication()));
    app.call(Request::OnboardingComplete {
        provider: Some(Provider::Substack),
        join_network: false,
        import_history: true,
    })
    .await
    .unwrap();
    // Simulate a crash while a job was running.
    drop(app);
    let path = root.path().join("onboarding.toml");
    let raw = std::fs::read_to_string(&path)
        .unwrap()
        .replace("queued", "running");
    std::fs::write(&path, raw).unwrap();
    let app = host(root.path(), None);
    let server = mdt_api::listen(app.clone()).await.unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let response = mdt_api::remote(root.path(), &Request::OnboardingStatus)
                .await
                .unwrap()
                .unwrap();
            if response["data"]["setup"]["imports"] == "needs_attention" {
                assert!(
                    response["data"]["setup"]["detail"]
                        .as_str()
                        .unwrap()
                        .contains("Private provider address")
                );
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    drop(server);
    let retried = app.call(Request::OnboardingRetry).await.unwrap();
    assert_eq!(retried["setup"]["imports"], "queued");
    assert!(!app.discovery.config().unwrap().enabled);
}
