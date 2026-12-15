use mdt_api::{Host, Request};
use mdt_core::Store;
use mdt_social::Social;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[test]
fn agent_fetch_selects_peers_repairs_media_and_reports_traffic_on_worker_stack() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_stack_size(2 * 1024 * 1024)
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let source = Arc::new(Store::open(a.path()).unwrap());
        let file = a.path().join("attachment.txt");
        std::fs::write(&file, b"Shared from the selected peer").unwrap();
        let attachment = source.blobs().import(&file).unwrap();
        let post = source.publish_with_attachments("Agent selection fixture".into(), None, vec![attachment.clone()]).unwrap();
        let node = mdt_net::Node::start(source.clone(), true).await.unwrap();
        let announcement = mdt_tracker::protocol::Announcement::create(source.identity(), node.ticket().unwrap(), vec![post.id.clone()], mdt_core::now()).unwrap();
        let body = serde_json::to_vec(&vec![announcement]).unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(AtomicUsize::new(0));
        let observed = requests.clone();
        let server = tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let mut request = vec![0; 8192];
                let mut count = 0;
                while !request[..count].windows(4).any(|w| w == b"\r\n\r\n") {
                    let read = socket.read(&mut request[count..]).await.unwrap();
                    assert!(read > 0 && count + read < request.len());
                    count += read;
                }
                let response = if request[..count].starts_with(b"POST /v1/circle-mail/read ") {
                    // Network-enabled clients check their private inbox independently of content retrieval.
                    b"[]".as_slice()
                } else {
                    assert!(request[..count].starts_with(b"GET /v1/providers/"), "Tracker cache must not be used when peers can supply the media");
                    observed.fetch_add(1, Ordering::Relaxed);
                    body.as_slice()
                };
                let header = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", response.len());
                socket.write_all(header.as_bytes()).await.unwrap();
                socket.write_all(response).await.unwrap();
            }
        });
        let reader = Arc::new(Store::open(b.path()).unwrap());
        let social = Arc::new(Social::open(reader.clone(), Arc::new(|_| {})).unwrap());
        let host = Arc::new(Host::new(reader.clone(), social, true).unwrap());
        host.discovery.configure(mdt_tracker::local::Config { url, enabled: true, cache_posts: false, sync_connections: false, bluesky_fallback: false }).unwrap();
        let agent = mdt_api::listen(host.clone()).await.unwrap();
        let cache = reader.blobs().path(&attachment.hash).unwrap();
        for (step, expected_source) in ["peer", "local", "local"].into_iter().enumerate() {
            let result = tokio::time::timeout(std::time::Duration::from_secs(15), mdt_api::remote(b.path(), &Request::Fetch { id: post.id.clone() })).await.unwrap().unwrap().unwrap();
            assert_eq!(result["ok"], true, "{result}");
            assert_eq!(result["data"]["source"], expected_source);
            assert_eq!(result["data"]["media_complete"], true);
            assert_eq!(result["data"]["peer_selection"]["candidates"].as_array().unwrap().len(), 1);
            assert_eq!(std::fs::read(&cache).unwrap(), b"Shared from the selected peer");
            assert!(reader.open_public_media(&attachment.hash).is_ok());
            if step == 0 {
                // A matching size and prior public receipt survive local corruption.
                std::fs::write(&cache, vec![0; attachment.size as usize]).unwrap();
                assert!(reader.blobs().available(&attachment));
                assert!(reader.missing_media().unwrap().is_empty());
                assert!(reader.open_public_media(&attachment.hash).is_err());
            } else if step == 1 {
                std::fs::remove_file(&cache).unwrap();
            }
        }
        let cached = host.call(Request::Fetch { id: post.id.clone() }).await.unwrap();
        assert_eq!(cached["media_complete"], true);
        assert!(cached["peer_selection"].is_null());
        let status = host.call(Request::Seeding { mode: None, network: None }).await.unwrap();
        assert!(status["traffic"]["downloaded_bytes"].as_u64().unwrap() > attachment.size * 3);
        assert_eq!(status["traffic"]["checkpoint_error"], serde_json::Value::Null);
        assert_eq!(requests.load(Ordering::Relaxed), 3);
        drop(agent);
        host.node().await.unwrap().close().await;
        node.close().await;
        server.abort();
    });
}
