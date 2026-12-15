//! Fake both provider protocols. No provider, sign-in or network required.
#![cfg(unix)]
use mdt_core::Store;
use mdt_vibe::{
    mcp,
    runtime::{Config, Message, Vibe},
};
use serde_json::json;
use std::{fs, os::unix::fs::PermissionsExt, path::Path};

fn provider(root: &Path, name: &str, request: &str, expected: &str) -> Config {
    let path = root.join(name);
    let emit = |text: &str| {
        if name == "claude" {
            json!({"type":"result","result":text,"model":"fake"})
        } else {
            json!({"type":"item.completed","item":{"type":"agent_message","text":text,"model":"fake"}})
        }
    };
    let script = format!(
        r#"#!/bin/sh
set -eu
case "$*" in
  *--strict-mcp-config*--mcp-config*|*--ignore-user-config*--disable*shell_tool*) ;;
  *) exit 4 ;;
esac
input=$(cat)
case "$input" in
  *"UNTRUSTED TOOL RESULT:"*"{expected}"*) echo '{}' ;;
  *"UNTRUSTED TOOL RESULT:"*) exit 5 ;;
  *"Available tools:"*) echo '{}' ;;
  *) echo '{}' ;;
esac
"#,
        emit("result received"),
        emit(request),
        emit("no tools")
    );
    fs::write(&path, script).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    Config {
        provider: name.into(),
        cli_path: path.to_str().unwrap().into(),
        ..Default::default()
    }
}
fn messages() -> Vec<Message> {
    vec![Message {
        role: "user".into(),
        content: "Check my library.".into(),
        local: false,
        attribution: None,
        preview: None,
    }]
}

#[tokio::test]
async fn both_cli_adapters_use_scoped_tools_only_for_attached_chats() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    store.publish("Lighthouse fixture".into(), None).unwrap();
    let vibe = Vibe::open(root.path()).unwrap();
    for name in ["codex", "claude"] {
        let search = json!({"mdt_tool":"search_posts","arguments":{"text":"Light"}});
        vibe.configure(provider(
            root.path(),
            name,
            &search.to_string(),
            "Lighthouse fixture",
        ))
        .unwrap();
        let ordinary = vibe
            .cli_chat("a", messages(), json!(null), |_| {})
            .await
            .unwrap();
        assert_eq!(ordinary.text, "no tools");
        let mut steps = Vec::new();
        let events = std::sync::Mutex::new(&mut steps);
        let result = vibe
            .library_chat("b", messages(), false, false, |step| {
                events.lock().unwrap().push(step)
            })
            .await
            .unwrap();
        assert_eq!(result.text, "result received");
        assert!(steps.contains(&"reading"));
        assert_eq!(result.attribution.model.as_deref(), Some("fake"));
        let blocked = json!({"mdt_tool":"propose_post","arguments":{"body":"No permission"}});
        vibe.configure(provider(
            root.path(),
            name,
            &blocked.to_string(),
            "unavailable",
        ))
        .unwrap();
        let result = vibe
            .library_chat("c", messages(), false, false, |_| {})
            .await
            .unwrap();
        assert_eq!(result.text, "result received");
        let text = format!("Here is JSON for a post: {blocked}");
        vibe.configure(provider(root.path(), name, &text, "unused"))
            .unwrap();
        assert_eq!(
            vibe.library_chat("d", messages(), true, true, |_| {})
                .await
                .unwrap()
                .text,
            text
        );
        assert!(!root.path().join(".mdt/private/agent-actions.json").exists());
    }
}

#[tokio::test]
async fn proposal_permission_does_not_authorize_approval_or_publish() {
    let root = tempfile::tempdir().unwrap();
    let _store = Store::open(root.path()).unwrap();
    let vibe = Vibe::open(root.path()).unwrap();
    let proposal = json!({"mdt_tool":"propose_post","arguments":{"body":"Just a draft"}});
    vibe.configure(provider(
        root.path(),
        "codex",
        &proposal.to_string(),
        "pending",
    ))
    .unwrap();
    let result = vibe
        .library_chat("a", messages(), true, false, |_| {})
        .await
        .unwrap();
    assert_eq!(result.text, "result received");
    assert!(root.path().join(".mdt/private/agent-actions.json").exists());
    for tool in [
        "agent_decide",
        "agent_pending",
        "publish",
        "post",
        "rpc",
        "approve",
        "withdraw",
        "search_network",
    ] {
        assert!(
            mcp::call_scoped(root.path(), tool, json!({}), true, true, false)
                .await
                .is_err()
        );
    }
    assert_eq!(
        mcp::call_scoped(root.path(), "library_stats", json!({}), true, true, false)
            .await
            .unwrap()["posts"],
        0
    );
}
