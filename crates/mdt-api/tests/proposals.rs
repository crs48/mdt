use mdt_api::{
    Host, Request,
    agent::{propose, tools},
};
use mdt_core::{Identity, Store, catalog::Catalog};
use mdt_social::Social;
use serde_json::{Value, json};
use std::{fs, path::Path, sync::Arc};

fn host(root: &Path) -> Arc<Host> {
    let store = Arc::new(Store::open(root).unwrap());
    let social = Arc::new(Social::open(store.clone(), Arc::new(|_| {})).unwrap());
    Arc::new(Host::new(store, social, true).unwrap())
}

fn decide(proposal: &Value, approve: bool) -> Request {
    Request::AgentDecide {
        id: proposal["id"].as_str().unwrap().into(),
        approve,
    }
}

#[tokio::test]
async fn proposals_are_not_requests_and_cannot_choose_files_or_approval() {
    let root = tempfile::tempdir().unwrap();
    let app = host(root.path());
    let author = "a".repeat(64);
    let descriptors = tools();
    assert!(
        descriptors
            .iter()
            .all(|d| d["name"].as_str().unwrap().starts_with("propose_")
                && d["inputSchema"]["additionalProperties"] == false)
    );
    for (name, args) in [
        ("agent_decide", json!({"id":author,"approve":true})),
        ("propose_agent_decide", json!({"id":author,"approve":true})),
        ("propose_follow", json!({"author":author,"kind":"post"})),
        ("propose_follow", json!({"author":"../other-profile"})),
        (
            "propose_follow",
            json!({"author":app.store.identity().public_key()}),
        ),
        (
            "propose_invite",
            json!({"circle_id":"./bad","recipient":author}),
        ),
        (
            "propose_post",
            json!({"body":"hello","attachments":["/private/file"]}),
        ),
        (
            "propose_post",
            json!({"body":"hello","destinations":["bluesky"]}),
        ),
        (
            "propose_post",
            json!({"body":"hello","reply_to":author,"circle_id":"a".repeat(16)}),
        ),
        (
            "propose_post",
            json!({"body":"<!-- mdt.audience {\"id\":\"abcdefghijklmnop\"} -->\nsecret"}),
        ),
        ("propose_post", json!({"body":"\u{202e}hidden"})),
        ("propose_post", json!({"body":"a".repeat(16_385)})),
        ("propose_seeding", json!({"network":"unknown-network"})),
        (
            "propose_post",
            json!({"body":format!("[Repost](mdt://post/{author})")}),
        ),
        ("propose_seeding", json!({})),
        ("propose_sync", json!({"ticket":"mdt1:unverified"})),
        ("propose_morning", json!({"base":"default","plan":"{}"})),
    ] {
        assert!(propose(root.path(), name, args).is_err(), "{name}");
    }
    assert!(
        app.call(Request::AgentDecide {
            id: "../other-profile".into(),
            approve: true
        })
        .await
        .is_err()
    );
    assert_eq!(app.call(Request::AgentPending).await.unwrap(), json!([]));
}

#[tokio::test]
async fn approved_post_is_ai_credited_and_claimed_only_once() {
    let root = tempfile::tempdir().unwrap();
    let app = host(root.path());
    let draft = || propose(root.path(), "propose_post", json!({"body":"Hello **MDT**"})).unwrap();
    let pending = draft();
    assert_eq!(pending, draft());
    assert_eq!(
        app.call(Request::AgentPending).await.unwrap(),
        json!([pending])
    );
    assert_eq!(
        Catalog::open(root.path())
            .unwrap()
            .stats(false)
            .unwrap()
            .posts,
        0
    );
    let approve = || {
        let app = app.clone();
        let request = decide(&pending, true);
        tokio::spawn(async move { app.call(request).await })
    };
    let (first, second) = tokio::try_join!(approve(), approve()).unwrap();
    assert_ne!(first.is_ok(), second.is_ok());
    let post = first.or(second).unwrap();
    let post = &post["result"]["post"];
    assert_eq!(post["body"], "Hello **MDT**");
    assert_eq!(post["metadata"]["ai"][0]["provider"], "unknown");
    assert_eq!(
        Catalog::open(root.path())
            .unwrap()
            .stats(false)
            .unwrap()
            .posts,
        1
    );
    assert!(app.call(decide(&pending, true)).await.is_err());
    let reply = propose(
        root.path(),
        "propose_post",
        json!({"body":"A reply","reply_to":post["id"]}),
    )
    .unwrap();
    let result = app.call(decide(&reply, true)).await.unwrap();
    assert_eq!(result["result"]["post"]["metadata"]["reply_to"], post["id"]);
    assert_eq!(app.call(Request::AgentPending).await.unwrap(), json!([]));
    assert_ne!(draft()["id"], pending["id"]);
}

#[tokio::test]
async fn queue_survives_restart_and_is_bound_to_reviewed_action_and_identity() {
    let root = tempfile::tempdir().unwrap();
    let app = host(root.path());
    let author = "b".repeat(64);
    let proposal = propose(
        root.path(),
        "propose_follow",
        json!({"author":author,"name":"Bob"}),
    )
    .unwrap();
    drop(app);
    let app = host(root.path());
    assert_eq!(
        app.call(Request::AgentPending).await.unwrap(),
        json!([proposal])
    );
    let path = root.path().join(".mdt/private/agent-actions.json");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o077, 0);
    }
    let saved: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    for (key, value) in [
        (
            "action",
            json!({"kind":"follow","author":"c".repeat(64),"name":"Bob","enabled":true}),
        ),
        ("created_at", json!(mdt_core::now() - 1800)),
        ("profile_author", json!("d".repeat(64))),
    ] {
        let mut modified = saved.clone();
        modified[0][key] = value;
        fs::write(&path, serde_json::to_vec(&modified).unwrap()).unwrap();
        assert!(app.call(decide(&proposal, true)).await.is_err());
        assert!(app.store.follows().unwrap().is_empty());
    }
    assert_eq!(app.call(Request::AgentPending).await.unwrap(), json!([]));
}

#[tokio::test]
async fn trusted_review_uses_live_profile_and_never_retries_a_failed_decision() {
    let root = tempfile::tempdir().unwrap();
    let app = host(root.path());
    let author = "e".repeat(64);
    for enabled in [true, false] {
        let follow = propose(
            root.path(),
            "propose_follow",
            json!({"author":author,"enabled":enabled}),
        )
        .unwrap();
        let reply = app.call(decide(&follow, true)).await.unwrap();
        assert_eq!(reply["result"]["following"], enabled);
        assert_eq!(app.store.follows().unwrap().len(), usize::from(enabled));
    }
    let invite = propose(
        root.path(),
        "propose_invite",
        json!({"circle_id":"a".repeat(16),"recipient":author}),
    )
    .unwrap();
    assert_eq!(
        app.call(decide(&invite, false)).await.unwrap()["approved"],
        false
    );
    assert!(app.call(decide(&invite, true)).await.is_err());
    let plan = |take| {
        propose(
            root.path(),
            "propose_morning",
            json!({"base":"default","plan":json!([1,"following",50,[["take",take]]]).to_string()}),
        )
        .unwrap()
    };
    let approved = plan(5);
    let stale = plan(6);
    app.call(decide(&approved, true)).await.unwrap();
    assert!(app.call(decide(&stale, true)).await.is_err());
    assert_eq!(
        app.store.morning_recipe().unwrap().plan,
        approved["action"]["plan"]
    );
    assert_eq!(app.call(Request::AgentPending).await.unwrap(), json!([]));
}

#[tokio::test]
async fn repeat_follow_preserves_private_alias_and_blocking_invalidates_approval() {
    let root = tempfile::tempdir().unwrap();
    let app = host(root.path());
    let author = "c".repeat(64);
    app.store.follow(&author, "Local alias", true).unwrap();
    let follow = || propose(root.path(), "propose_follow", json!({"author":author})).unwrap();
    let pending = follow();
    assert!(!pending.to_string().contains("Local alias"));
    assert_eq!(
        app.call(decide(&pending, true)).await.unwrap()["result"]["unchanged"],
        true
    );
    assert_eq!(app.store.follows().unwrap()[0].name, "Local alias");
    app.store.follow(&author, "", false).unwrap();
    let second = follow();
    app.store.block(&author).unwrap();
    assert!(app.call(decide(&second, true)).await.is_err());
    assert!(app.store.follows().unwrap().is_empty());
}

#[tokio::test]
async fn invitation_review_and_approval_use_the_author_behind_a_mail_address() {
    let root = tempfile::tempdir().unwrap();
    let app = host(root.path());
    let circle = app
        .store
        .save_named_circle(None, "engineers", "host.example")
        .unwrap();
    let invite = |recipient: &str| {
        propose(
            root.path(),
            "propose_invite",
            json!({"circle_id":circle.id,"recipient":recipient}),
        )
    };
    assert!(invite("mdt-mail-v1:invalid").is_err());
    assert!(invite(&app.store.identity().mail_address()).is_err());
    let peer = Identity::generate();
    let address = peer.mail_address();
    let author = peer.public_key();
    let pending = invite(&address).unwrap();
    assert_eq!(pending["action"]["recipient"], address);
    assert_eq!(
        pending["summary"],
        format!(
            "Invite {author} to circle {} and share its roster",
            circle.id
        )
    );
    app.store.block(&author).unwrap();
    let err = app.call(decide(&pending, true)).await.unwrap_err();
    assert!(err.to_string().contains("Author blocked"));

    let member = Identity::generate();
    app.store
        .circle_invitation(&circle.id, &member.mail_address(), true)
        .unwrap();
    for recipient in [member.mail_address(), member.public_key()] {
        let pending = invite(&recipient).unwrap();
        let err = app.call(decide(&pending, true)).await.unwrap_err();
        assert!(err.to_string().contains("already belongs"));
    }
}

#[tokio::test]
async fn approved_peer_actions_use_signed_ticket_and_local_upload_budget() {
    let source = tempfile::tempdir().unwrap();
    let destination = tempfile::tempdir().unwrap();
    let alice = host(source.path());
    let bob = host(destination.path());
    alice.store.publish("Shared".into(), None).unwrap();
    let ticket = alice.call(Request::Ticket).await.unwrap();
    let sync = propose(
        destination.path(),
        "propose_sync",
        json!({"ticket":ticket["ticket"]}),
    )
    .unwrap();
    assert!(bob.node.lock().await.is_none());
    assert_eq!(
        bob.call(decide(&sync, true)).await.unwrap()["result"]["received"],
        1
    );
    let stop = propose(destination.path(), "propose_seeding", json!({"mode":"off"})).unwrap();
    let result = bob.call(decide(&stop, true)).await.unwrap();
    assert_eq!(result["result"]["config"]["mode"], "off");
    alice.node().await.unwrap().close().await;
    bob.node().await.unwrap().close().await;
}
