use mdt_api::{Host, Request};
use mdt_core::Store;
use mdt_social::Social;
use std::{sync::Arc, time::Duration};

#[test]
fn discovery_runs_through_the_daemon_on_a_standard_worker_stack() {
    // Test-harness threads have more stack than the CLI's Tokio workers. Exercise
    // the real agent listener on an explicit 2 MiB worker, without public services.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_stack_size(2 * 1024 * 1024)
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let root = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::open(root.path()).unwrap());
        let social = Arc::new(Social::open(store.clone(), Arc::new(|_| {})).unwrap());
        let host = Arc::new(Host::new(store, social, true).unwrap());
        let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", closed.local_addr().unwrap());
        drop(closed);
        host.discovery
            .configure(mdt_tracker::local::Config {
                url,
                enabled: true,
                cache_posts: false,
                sync_connections: false,
                bluesky_fallback: false,
            })
            .unwrap();
        let server = mdt_api::listen(host.clone()).await.unwrap();
        let response = tokio::time::timeout(
            Duration::from_secs(15),
            mdt_api::remote(root.path(), &Request::Discover),
        )
        .await
        .unwrap()
        .unwrap()
        .unwrap();
        assert_eq!(response["ok"], true, "{response}");
        assert_eq!(response["data"]["status"], "needs_attention");
        assert!(response["data"]["primary_error"].is_string());
        let status = mdt_api::remote(root.path(), &Request::NetworkStatus)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(status["ok"], true);
        assert_eq!(status["data"]["progress"]["status"], "needs_attention");
        assert_eq!(status["data"]["busy"], false);
        drop(server);
        host.node().await.unwrap().close().await;
    });
}
