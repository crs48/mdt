use mdt_core::Store;
use mdt_vibe::mcp;
use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};

/// Exercise the real authenticated loopback transport against a disposable
/// service. No search terms or test documents reach an external tracker.
#[tokio::test]
async fn tracker_requires_opt_in_and_only_receives_the_query() {
    let root = tempfile::tempdir().unwrap();
    let _store = Store::open(root.path()).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = json!({"address":listener.local_addr().unwrap(),"token":"fake-token"});
    std::fs::write(
        root.path().join("agent-endpoint.json"),
        endpoint.to_string(),
    )
    .unwrap();
    let bridge = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let size = socket.read_u32().await.unwrap();
        let mut data = vec![0; size as usize];
        socket.read_exact(&mut data).await.unwrap();
        let frame: Value = serde_json::from_slice(&data).unwrap();
        assert_eq!(frame["token"], "fake-token");
        let req = &frame["request"];
        assert_eq!(req["method"], "agent_network_search");
        assert_eq!(req["text"], "water");
        assert_eq!(req["limit"], 2);
        let posts = json!([{"id":"2".repeat(64),"author":"a".repeat(64),"name":"Ann","body":"water","body_truncated":false}]);
        let response = mdt_api::success(json!({"posts":posts,"next":null})).to_string();
        socket.write_u32(response.len() as u32).await.unwrap();
        socket.write_all(response.as_bytes()).await.unwrap();
    });
    for (network, args) in [
        (false, json!({"text":"must not leave"})),
        (true, json!({"text":"test","url":"https://example.org/"})),
        (true, json!({"text":"test","include_private":true})),
    ] {
        assert!(
            mcp::call_scoped(root.path(), "search_network", args, true, true, network)
                .await
                .is_err()
        );
    }
    let data = mcp::call_scoped(
        root.path(),
        "search_network",
        json!({"text":"water","limit":2}),
        false,
        false,
        true,
    )
    .await
    .unwrap();
    bridge.await.unwrap();
    assert_eq!(data["posts"].as_array().unwrap().len(), 1);
    assert_eq!(data["posts"][0]["name"], "Ann");
    assert_eq!(data["posts"][0]["body_truncated"], false);
    assert!(!data.to_string().contains("fake-token"));
}
