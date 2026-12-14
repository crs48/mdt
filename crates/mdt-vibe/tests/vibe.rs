use mdt_core::{Document, Store, catalog::Catalog};
use mdt_vibe::{
    mcp,
    preview::Preview,
    runtime::{Config, Transport, Vibe, local_endpoint},
};

#[test]
fn model_servers_require_explicit_local_network_consent() {
    use mdt_vibe::runtime::model_endpoint;
    for url in [
        "http://192.168.1.20:11434/v1",
        "http://10.0.0.2/v1",
        "http://[fd00::1]:8080/v1",
    ] {
        assert!(model_endpoint(url, false).is_err());
        assert!(model_endpoint(url, true).is_ok());
    }
    for url in [
        "http://169.254.169.254/",
        "http://example.com/",
        "http://8.8.8.8/",
        "http://[fe80::1]/",
        "http://user@192.168.1.1/",
    ] {
        assert!(model_endpoint(url, true).is_err());
    }
}
use serde_json::json;

#[test]
fn toml_migration_preserves_model_configuration_chat_and_generated_code() {
    use mdt_vibe::runtime::{Message, Workspace};
    use std::fs;
    let root = tempfile::tempdir().unwrap();
    let config = Config {
        model: "local-model".into(),
        include_private: true,
        ..Default::default()
    };
    let workspace = Workspace {
        chats: vec![],
        code: "<script>\nconst x = '\"\"\"';\n</script>\r\n世界".into(),
        messages: vec![Message {
            local: false,
            preview: None,
            attribution: None,
            role: "user".into(),
            content: "Show my **posts**\n+++\n---\n".into(),
        }],
    };
    fs::write(
        root.path().join("vibe-config.json"),
        serde_json::to_vec(&config).unwrap(),
    )
    .unwrap();
    fs::write(
        root.path().join("vibe-workspace.json"),
        serde_json::to_vec(&workspace).unwrap(),
    )
    .unwrap();
    let vibe = Vibe::open(root.path()).unwrap();
    let snapshot = vibe.snapshot().unwrap();
    assert_eq!(
        serde_json::to_value(snapshot.config).unwrap(),
        serde_json::to_value(&config).unwrap()
    );
    assert_eq!(
        serde_json::to_value(snapshot.workspace).unwrap(),
        serde_json::to_value(&workspace).unwrap()
    );
    assert!(root.path().join("vibe-config.json.migrated").is_file());
    assert!(root.path().join("vibe-workspace.json.migrated").is_file());
    vibe.configure(Config {
        model: "second-model".into(),
        ..config
    })
    .unwrap();
    vibe.save_workspace(workspace.clone()).unwrap();
    drop(vibe);
    let vibe = Vibe::open(root.path()).unwrap();
    assert_eq!(vibe.snapshot().unwrap().config.model, "second-model");
    assert_eq!(vibe.snapshot().unwrap().workspace.code, workspace.code);
    drop(vibe);
    fs::write(root.path().join("vibe-workspace.toml"), "broken = [").unwrap();
    assert!(Vibe::open(root.path()).is_err());
}
#[test]
fn scope_is_fixed_outside_the_model_and_preview() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    store.publish("Public".into(), None).unwrap();
    let private = Document::create(
        store.identity(),
        "Local",
        "Private imported text".into(),
        None,
        None,
    )
    .unwrap();
    store
        .import_document(&private.to_markdown().unwrap())
        .unwrap();
    let catalog = Catalog::open(root.path()).unwrap();
    assert_eq!(
        mcp::call(&catalog, "library_stats", json!({}), false).unwrap()["posts"],
        1
    );
    assert_eq!(
        mcp::call(&catalog, "library_stats", json!({}), true).unwrap()["posts"],
        2
    );
    assert!(
        mcp::call(
            &catalog,
            "search_posts",
            json!({"include_private":true}),
            false
        )
        .is_err()
    );
    let preview = Preview::default();
    preview.set("<h1>View</h1>".into(), false).unwrap();
    let (_, bytes) = preview
        .response(root.path(), "mdt-plugin://localhost/stats")
        .unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&bytes).unwrap()["posts"],
        1
    );
    preview.clear();
    assert!(
        preview
            .response(root.path(), "mdt-plugin://localhost/stats")
            .is_err()
    );
    let result=mcp::respond(&catalog,json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"publish","arguments":{"body":"bad"}}}),false).unwrap();
    assert_eq!(result["result"]["isError"], true);
}
#[test]
fn local_transport_rejects_remote_urls() {
    for url in [
        "https://example.com/v1",
        "http://192.168.0.2/v1",
        "http://127.0.0.1.evil.test/v1",
        "http://user:password@localhost/v1",
        "file:///tmp/x",
        "http://localhost/v1?key=abc",
    ] {
        assert!(local_endpoint(url).is_err(), "{url}");
    }
    for url in [
        "http://127.0.0.1:11434/v1",
        "http://[::1]:11434/v1",
        "http://localhost:1234/v1",
    ] {
        assert!(local_endpoint(url).is_ok(), "{url}");
    }
}
#[tokio::test]
async fn native_transport_preserves_stream_bytes_and_reports_status() {
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };
    let root = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut raw = [0; 8192];
        let count = socket.read(&mut raw).await.unwrap();
        assert!(count > 0);
        let payload = "data: café 🎈\n\n";
        let header = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            payload.len()
        );
        socket.write_all(header.as_bytes()).await.unwrap();
        for byte in payload.as_bytes() {
            socket.write_all(&[*byte]).await.unwrap();
        }
    });
    let vibe = Vibe::open(root.path()).unwrap();
    vibe.configure(Config {
        endpoint: format!("http://{address}/v1"),
        model: "fixture".into(),
        ..Default::default()
    })
    .unwrap();
    let bytes = std::sync::Mutex::new(vec![]);
    let started = std::sync::Mutex::new(false);
    vibe.request("test", r#"{"model":"fixture","messages":[]}"#, |event| {
        match event {
            Transport::Start { status, .. } => {
                assert_eq!(status, 200);
                *started.lock().unwrap() = true;
            }
            Transport::Chunk { data } => bytes.lock().unwrap().extend(data),
            Transport::End => {}
        }
        Ok(())
    })
    .await
    .unwrap();
    assert!(*started.lock().unwrap());
    assert_eq!(
        String::from_utf8(bytes.into_inner().unwrap()).unwrap(),
        "data: café 🎈\n\n"
    );
    server.await.unwrap();
}

#[test]
fn conversations_survive_restart_and_reject_duplicate_ids() {
    use mdt_vibe::runtime::{Conversation, Message, Vibe, Workspace};
    let root = tempfile::tempdir().unwrap();
    let vibe = Vibe::open(root.path()).unwrap();
    let mut old: Workspace = serde_json::from_str(r#"{"messages":[],"code":""}"#).unwrap();
    for id in ["one", "two"] {
        old.chats.push(Conversation {
            archived: id == "two",
            updated_at: 123,
            location: String::new(),
            id: id.into(),
            name: format!("Chat {id}"),
            code: String::new(),
            messages: vec![Message {
                local: false,
                preview: None,
                attribution: None,
                role: "user".into(),
                content: id.into(),
            }],
        });
    }
    old.chats[0].messages.push(Message {
        local: false,
        preview: None,
        role: "assistant".into(),
        content: "A draft".into(),
        attribution: Some(mdt_vibe::runtime::Attribution {
            provider: "claude".into(),
            model: Some("model-version".into()),
            reported: true,
        }),
    });
    old.chats[1].messages = vec![
        Message {
            local: true,
            preview: Some("review".into()),
            role: "assistant".into(),
            content: "a".repeat(10000),
            attribution: None
        };
        110
    ];
    for index in 2..30 {
        let mut extra = old.chats[0].clone();
        extra.id = index.to_string();
        old.chats.push(extra);
    }
    vibe.save_workspace(old.clone()).unwrap();
    old.chats[1].id = "one".into();
    assert!(vibe.save_workspace(old).is_err());
    drop(vibe);
    let chats = Vibe::open(root.path())
        .unwrap()
        .snapshot()
        .unwrap()
        .workspace
        .chats;
    assert_eq!(chats.len(), 30);
    assert!(chats[1].archived);
    assert_eq!(chats[1].updated_at, 123);
    assert_eq!(chats[1].messages.len(), 110);
    assert!(chats[1].messages[0].local);
    assert_eq!(chats[1].messages[0].preview.as_deref(), Some("review"));
    assert_eq!(chats[1].name, "Chat two");
    assert_eq!(chats[0].messages[0].content, "one");
    let saved = chats[0].messages[1].attribution.as_ref().unwrap();
    assert!(saved.reported);
    assert_eq!(saved.model.as_deref(), Some("model-version"));
}
