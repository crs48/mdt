use mdt_api::{Host, Request};
use mdt_core::Store;
use mdt_social::Social;
use std::{fs, sync::Arc};

fn host(root: &std::path::Path) -> Arc<Host> {
    let store = Arc::new(Store::open(root).unwrap());
    let social = Arc::new(Social::open(store.clone(), Arc::new(|_| {})).unwrap());
    Arc::new(Host::new(store, social, true).unwrap())
}

#[tokio::test]
async fn a_stale_remote_search_cannot_override_a_locally_known_withdrawal() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let root = tempfile::tempdir().unwrap();
    let app = host(root.path());
    let original = app.store.publish("Original".into(), None).unwrap();
    let offline = mdt_core::Document::create_revision(
        app.store.identity(),
        "Author",
        "Unseen offline edit".into(),
        &original,
        vec![original.id.clone()],
        vec![],
    )
    .unwrap();
    let active = app
        .store
        .publish("Another active post".into(), None)
        .unwrap();
    let (withdrawal, _) = app.store.withdraw(&original.id, String::new()).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    app.discovery
        .configure(mdt_tracker::local::Config {
            url: format!("http://{}", listener.local_addr().unwrap()),
            enabled: true,
            cache_posts: false,
            sync_connections: false,
            bluesky_fallback: false,
        })
        .unwrap();
    let response = serde_json::json!({"posts":[original, offline, withdrawal, active],"next":null})
        .to_string();
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut request = Vec::new();
        loop {
            let mut buffer = [0; 4096];
            let read = stream.read(&mut buffer).await.unwrap();
            assert!(read > 0 && request.len() < 16 * 1024);
            request.extend_from_slice(&buffer[..read]);
            if let Some(boundary) = request.windows(4).position(|w| w == b"\r\n\r\n") {
                let header = String::from_utf8_lossy(&request[..boundary]).to_ascii_lowercase();
                let length: usize = header
                    .lines()
                    .find_map(|l| l.strip_prefix("content-length:"))
                    .unwrap()
                    .trim()
                    .parse()
                    .unwrap();
                if request.len() >= boundary + 4 + length {
                    break;
                }
            }
        }
        stream.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", response.len(), response).as_bytes()).await.unwrap();
    });
    let page = app
        .call(Request::NetworkQuery {
            text: String::new(),
            author: None,
            cursor: None,
            limit: None,
        })
        .await
        .unwrap();
    assert_eq!(page["posts"].as_array().unwrap().len(), 1);
    assert_eq!(page["posts"][0]["id"], active.id);
    assert!(app.call(Request::Fetch { id: original.id }).await.is_err());
    server.await.unwrap();
}

#[tokio::test]
async fn withdrawal_bridge_retains_local_archives_and_is_idempotent() {
    let root = tempfile::tempdir().unwrap();
    let app = host(root.path());
    let _server = mdt_api::listen(app.clone()).await.unwrap();
    let original = app
        .store
        .publish("Retained for verification".into(), None)
        .unwrap();
    let request = || Request::Withdraw {
        id: original.id.clone(),
        reason: String::new(),
    };
    let first = mdt_api::remote(root.path(), &request())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(first["ok"], true, "{first}");
    assert_eq!(first["data"]["content_retained"], true);
    assert_eq!(first["data"]["delivered"], false);
    assert_eq!(app.call(request()).await.unwrap()["replayed"], true);
    assert!(
        app.call(Request::ReadVersion {
            id: original.id.clone(),
            include_private: false
        })
        .await
        .is_err()
    );
    assert_eq!(
        app.call(Request::ReadVersion {
            id: original.id.clone(),
            include_private: true
        })
        .await
        .unwrap()["body"],
        original.body
    );
    assert!(
        app.call(Request::Share {
            id: original.id.clone()
        })
        .await
        .is_err()
    );
    let history = app
        .call(Request::History {
            id: original.id,
            include_private: true,
            after: None,
        })
        .await
        .unwrap();
    assert_eq!(history["withdrawn"], true);
    assert_eq!(history["withdrawals"][0], first["data"]["withdrawal"]["id"]);
}

#[tokio::test]
async fn revision_drafts_and_flat_collections_work_through_the_agent_bridge() {
    let root = tempfile::tempdir().unwrap();
    let app = host(root.path());
    let _server = mdt_api::listen(app.clone()).await.unwrap();
    let original = app
        .store
        .publish("Original agent post".into(), None)
        .unwrap();
    let draft = app
        .call(Request::DraftEdit {
            id: original.id.clone(),
            path: None,
        })
        .await
        .unwrap();
    let path = std::path::PathBuf::from(draft["path"].as_str().unwrap());
    let text = fs::read_to_string(&path)
        .unwrap()
        .replace("Original agent post", "Revised agent post");
    fs::write(&path, text).unwrap();
    let publish = || Request::PublishFile {
        path: path.clone(),
        witness_policy: None,
        idempotency_key: None,
        resolve_mentions: false,
        destinations: vec![],
    };
    let first = mdt_api::remote(root.path(), &publish())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(first["ok"], true, "{first}");
    let id = first["data"]["post"]["id"].as_str().unwrap().to_owned();
    assert_eq!(
        first["data"]["post"]["metadata"]["revision"]["root"],
        original.id
    );
    assert_eq!(app.call(publish()).await.unwrap()["replayed"], true);
    let history = app
        .call(Request::History {
            id: id.clone(),
            include_private: false,
            after: None,
        })
        .await
        .unwrap();
    assert_eq!(history["versions"].as_array().unwrap().len(), 2);
    let destination = root.path().join("flat-export");
    let exported = app
        .call(Request::ExportCollection {
            path: destination.clone(),
            flat: true,
            include_private: false,
        })
        .await
        .unwrap();
    assert_eq!(exported["documents"], 2);
    assert!(destination.join(format!("{id}.mdt")).is_file());
    let recipient = tempfile::tempdir().unwrap();
    let other = host(recipient.path());
    let imported = other
        .call(Request::ImportCollection { path: destination })
        .await
        .unwrap();
    assert_eq!(imported["imported"], 2);
    assert!(
        other
            .call(Request::History {
                id: id.clone(),
                include_private: false,
                after: None
            })
            .await
            .is_err()
    );
    assert_eq!(
        other
            .call(Request::History {
                id: id.clone(),
                include_private: true,
                after: None
            })
            .await
            .unwrap()["heads"][0],
        id
    );
}

#[tokio::test]
async fn ready_outbox_is_opt_in_account_bound_and_idempotent_after_restart() {
    let root = tempfile::tempdir().unwrap();
    let app = host(root.path());
    let account = app.store.identity().public_key();
    let folder = root.path().join("outbox/agent-job-1");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("post.md"), "My agent's portable post").unwrap();
    let run = || Request::WatchOutbox {
        account: account.clone(),
        destinations: vec![],
    };
    assert!(
        app.call(run()).await.unwrap()["processed"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    fs::write(folder.join(".ready"), "").unwrap();
    assert!(
        app.call(Request::WatchOutbox {
            account: "f".repeat(64),
            destinations: vec![]
        })
        .await
        .is_err()
    );
    assert!(folder.exists());
    let first = app.call(run()).await.unwrap();
    assert_eq!(first["processed"][0]["ok"], true);
    let id = first["processed"][0]["id"].clone();
    assert!(!folder.exists());
    drop(app);
    let app = host(root.path());
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("post.md"), "My agent's portable post").unwrap();
    fs::write(folder.join(".ready"), "").unwrap();
    let again = app.call(run()).await.unwrap();
    assert_eq!(again["processed"][0]["id"], id);
    assert_eq!(again["processed"][0]["replayed"], true);
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("post.md"), "Different content, same request ID").unwrap();
    fs::write(folder.join(".ready"), "").unwrap();
    assert_eq!(app.call(run()).await.unwrap()["processed"][0]["ok"], false);
    assert_eq!(app.store.public_page(0).unwrap().posts.len(), 1);
}

#[tokio::test]
async fn file_commands_work_through_the_running_app_bridge() {
    let root = tempfile::tempdir().unwrap();
    let app = host(root.path());
    let _server = mdt_api::listen(app.clone()).await.unwrap();
    let path = root.path().join("draft.md");
    fs::write(&path, "From a standalone Markdown file\n").unwrap();
    let request = Request::PublishFile {
        path,
        witness_policy: None,
        idempotency_key: Some("file-test".into()),
        resolve_mentions: false,
        destinations: vec![],
    };
    let posted = mdt_api::remote(root.path(), &request)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(posted["ok"], true);
    let id = posted["data"]["post"]["id"].as_str().unwrap().to_owned();
    let bundle = root.path().join("keep.mdt.zip");
    let exported = mdt_api::remote(
        root.path(),
        &Request::ExportFile {
            id: id.clone(),
            path: bundle.clone(),
        },
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(exported["ok"], true);
    let rebuilt = mdt_api::remote(root.path(), &Request::IndexRebuild)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(rebuilt["data"]["public"], 1);
    assert_eq!(mdt_core::portable::load(&bundle).unwrap().post.id, id);
}

#[tokio::test]
async fn a_claimed_request_resumes_after_restart_with_its_original_policy() {
    let root = tempfile::tempdir().unwrap();
    let app = host(root.path());
    let account = app.store.identity().public_key();
    let folder = root.path().join("outbox/interrupted");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("post.md"), "Resume this claimed file").unwrap();
    fs::write(folder.join(".ready"), "").unwrap();
    {
        let queue = mdt_core::queue::Queue::open(&app.store, &account, &[]).unwrap();
        assert_eq!(queue.jobs().unwrap().len(), 1);
        assert!(!folder.exists());
    }
    drop(app);
    let app = host(root.path());
    assert!(
        app.call(Request::WatchOutbox {
            account: account.clone(),
            destinations: vec!["x".into()]
        })
        .await
        .is_err()
    );
    let resumed = app
        .call(Request::WatchOutbox {
            account,
            destinations: vec![],
        })
        .await
        .unwrap();
    assert_eq!(resumed["processed"][0]["ok"], true);
    assert_eq!(app.store.public_page(0).unwrap().posts.len(), 1);
}

#[tokio::test]
async fn filesystem_alone_recovers_all_local_indexes_and_private_state() {
    use mdt_social::{
        contacts::Contacts,
        graph::{Graph, Person},
    };
    let root = tempfile::tempdir().unwrap();
    let app = host(root.path());
    let author = app.store.identity().public_key();
    app.store
        .set_setting("name", "File authority fixture")
        .unwrap();
    app.social
        .configure_x("public-client-fixture".into())
        .unwrap();
    assert!(root.path().join("social.toml").is_file());
    let media_path = root.path().join("attachment.txt");
    fs::write(&media_path, "Retained adjacent media").unwrap();
    let attachment = app.store.blobs().import(&media_path).unwrap();
    let post = app
        .store
        .publish_with_attachments("File-backed post".into(), None, vec![attachment.clone()])
        .unwrap();
    let friend = mdt_core::Identity::generate().public_key();
    app.store.follow(&friend, "Friend", true).unwrap();
    let vcard = "BEGIN:VCARD\nVERSION:3.0\nUID:private-fixture\nFN:Private Friend\nEMAIL:private@example.test\nTEL:+15551234567\nEND:VCARD\n";
    {
        Contacts::open(root.path()).unwrap().import(vcard).unwrap();
        let mut graph = Graph::open(root.path()).unwrap();
        let mut job = graph.start("x", "123", "following", false).unwrap();
        graph
            .apply(
                &mut job,
                &[Person {
                    id: "456".into(),
                    handle: "friend".into(),
                    name: "Friend".into(),
                    legacy_alias: None,
                }],
                Some("next-page".into()),
            )
            .unwrap();
    }
    app.discovery
        .configure(mdt_tracker::local::Config {
            url: "http://127.0.0.1:34567".into(),
            enabled: false,
            cache_posts: false,
            sync_connections: false,
            bluesky_fallback: false,
        })
        .unwrap();
    let report = app.call(Request::IndexRebuild).await.unwrap();
    assert_eq!(report["rebuilt_indexes"].as_array().unwrap().len(), 4);
    let info = app.call(Request::LibraryInfo).await.unwrap();
    assert_eq!(info["disposable_indexes"].as_array().unwrap().len(), 4);
    drop(app);
    for database in [
        "mdt.sqlite",
        "social-graph.sqlite",
        "private-contacts.sqlite",
        "discovery.sqlite",
    ] {
        for suffix in ["", "-wal", "-shm"] {
            let path = root.path().join(format!("{database}{suffix}"));
            if path.exists() {
                fs::remove_file(path).unwrap();
            }
        }
    }
    // The verified pool is also derivable from each retained post's adjacent media.
    fs::remove_dir_all(root.path().join("blobs")).unwrap();
    let recovered = host(root.path());
    assert_eq!(recovered.store.identity().public_key(), author);
    assert_eq!(
        recovered.social.snapshot().unwrap().settings.x_client_id,
        "public-client-fixture"
    );
    assert_eq!(recovered.store.name().unwrap(), "File authority fixture");
    assert_eq!(recovered.store.get(&post.id).unwrap().unwrap(), post);
    assert!(recovered.store.blobs().available(&attachment));
    assert_eq!(recovered.store.follows().unwrap()[0].author, friend);
    assert_eq!(
        Contacts::open(root.path())
            .unwrap()
            .summary()
            .unwrap()
            .emails,
        1
    );
    assert_eq!(
        Contacts::open(root.path())
            .unwrap()
            .import(vcard)
            .unwrap()
            .duplicates,
        1
    );
    let graph = Graph::open(root.path()).unwrap();
    assert_eq!(
        graph.jobs().unwrap()[0].cursor.as_deref(),
        Some("next-page")
    );
    assert_eq!(
        graph.page("x", "123", None, 10).unwrap().connections[0]
            .person
            .id,
        "456"
    );
    let config = recovered.discovery.config().unwrap();
    assert_eq!(config.url, "http://127.0.0.1:34567");
    assert!(!config.enabled && !config.cache_posts && !config.sync_connections);
    assert_eq!(recovered.store.public_page(0).unwrap().posts.len(), 1);
}

#[tokio::test]
async fn typed_drafts_bind_request_ids_and_update_only_the_selected_ballot() {
    use std::path::Path;
    let root = tempfile::tempdir().unwrap();
    let app = host(root.path());
    let draft = |fields: &str, body: &str| {
        let path = app.store.create_draft(None).unwrap();
        let file = fs::read_to_string(&path).unwrap();
        let (header, _) = file.split_once("\n+++\n").unwrap();
        fs::write(&path, format!("{header}\n{fields}\n+++\n{body}")).unwrap();
        path
    };
    let publish = |path: &Path| Request::PublishFile {
        path: path.into(),
        witness_policy: None,
        idempotency_key: None,
        resolve_mentions: false,
        destinations: vec![],
    };
    let question = draft(
        r#"[interaction]
kind = "question"
v = 1
prompt = "Pick one"
scope = "shared"
mode = "single"
options = [{id="a",label="Art"}, {id="b",label="Books"}]"#,
        "# Pick one",
    );
    let checked = app
        .call(Request::ValidateDraft {
            path: question.clone(),
        })
        .await
        .unwrap();
    assert_eq!(checked["interaction"]["options"][1]["label"], "Books");
    let poll = app.call(publish(&question)).await.unwrap();
    assert_eq!(poll["post"]["body"], "# Pick one");
    assert_eq!(poll["post"]["metadata"]["interaction"]["kind"], "question");
    let id = poll["post"]["id"].as_str().unwrap();
    let fields = format!(
        r#"reply_to = "{id}"
[interaction]
kind = "answer"
v = 1
profile = true
choice_ids = ["a"]"#
    );
    let answer = draft(&fields, "My choice.");
    let vote = app.call(publish(&answer)).await.unwrap();
    let answer_id = vote["post"]["id"].as_str().unwrap();
    assert_eq!(app.call(publish(&answer)).await.unwrap()["replayed"], true);
    let update = |path: &Path, from: &str, to: &str| {
        let text = fs::read_to_string(path).unwrap();
        let changed = text.replace(&format!("\"{from}\""), &format!("\"{to}\""));
        assert_ne!(text, changed);
        fs::write(path, changed).unwrap();
    };
    update(&answer, "a", "b");
    let mismatch = app.call(publish(&answer)).await.unwrap_err();
    assert!(
        mismatch.to_string().to_lowercase().contains("key"),
        "{mismatch}"
    );
    let duplicate = draft(&fields, "Again.");
    assert!(
        app.call(publish(&duplicate))
            .await
            .unwrap_err()
            .to_string()
            .contains("Already answered")
    );
    let edit = app.store.create_revision_draft(answer_id, None).unwrap();
    update(&edit, "a", "missing");
    assert!(app.call(publish(&edit)).await.is_err());
    let untyped = Request::Revise {
        interaction: None,
        parents: vec![answer_id.into()],
        witness_policy: None,
        body: "Plain text".into(),
        attachments: vec![],
        keep_media: true,
        idempotency_key: None,
    };
    assert!(
        app.call(untyped)
            .await
            .unwrap_err()
            .to_string()
            .contains("draft edit")
    );
    assert_eq!(app.store.question_totals(id).unwrap().counts["a"], 1);
    update(&edit, "missing", "b");
    let changed = app.call(publish(&edit)).await.unwrap();
    assert_eq!(changed["post"]["body"], vote["post"]["body"]);
    assert_ne!(changed["post"]["id"], answer_id);
    assert_eq!(app.call(publish(&edit)).await.unwrap()["replayed"], true);
    let totals = app.store.question_totals(id).unwrap();
    assert_eq!(
        (totals.total, totals.counts["a"], totals.counts["b"]),
        (1, 0, 1)
    );
}
