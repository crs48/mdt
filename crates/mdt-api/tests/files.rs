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
