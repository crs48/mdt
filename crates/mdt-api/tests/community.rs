use mdt_api::{Host, Request};
use mdt_core::Store;
use mdt_social::Social;
use std::sync::Arc;

fn device() -> (tempfile::TempDir, Host) {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(dir.path()).unwrap());
    let social = Arc::new(Social::open(store.clone(), Arc::new(|_| {})).unwrap());
    (dir, Host::new(store, social, true).unwrap())
}

#[tokio::test]
async fn onboarding_accepts_a_portable_invitation_without_a_provider_or_tracker() {
    let (_a, founder) = device();
    let (_b, guest) = device();
    let initial = guest.call(Request::OnboardingStatus).await.unwrap();
    let recipient = initial["community"]["author"].as_str().unwrap().to_string();
    assert_eq!(initial["community"]["available"], 0);
    let community = founder.call(Request::CommunityFound).await.unwrap();
    let root = community["root"].as_str().unwrap().to_string();
    let result = founder
        .call(Request::CommunityInvite { recipient })
        .await
        .unwrap();
    let invitation = result["invitation"].as_str().unwrap().replace('\n', "\r\n");
    let accepted = guest
        .call(Request::CommunityAccept { invitation, root })
        .await
        .unwrap();
    let next = guest.call(Request::OnboardingStatus).await.unwrap();
    assert_eq!(accepted, next["community"]);
    assert_eq!(accepted["available"], 2);
    assert_eq!(accepted["members"].as_array().unwrap().len(), 2);
    assert_eq!(next["setup"]["completed"], false);
    assert_eq!(next["network"]["config"]["enabled"], false);
}

#[tokio::test]
async fn signed_request_review_is_free_and_approval_is_idempotent() {
    use serde_json::json;
    let operation = |operation| {
        serde_json::from_value::<Request>(json!({"method":"invite_request","operation":operation}))
            .unwrap()
    };
    let (_a, founder) = device();
    let (_b, guest) = device();
    let initial = founder.call(Request::CommunityFound).await.unwrap();
    let ask = guest
        .call(operation(
            json!({"action":"link","intro":"I write about gardening."}),
        ))
        .await
        .unwrap();
    let review =
        |approve| operation(json!({"action":"review","link":ask["link"],"approve":approve}));
    assert_eq!(founder.call(review(false)).await.unwrap(), ask);
    assert_eq!(
        founder.call(Request::OnboardingStatus).await.unwrap()["community"],
        initial
    );
    let grant = founder.call(review(true)).await.unwrap();
    assert_eq!(founder.call(review(true)).await.unwrap(), grant);
    assert_eq!(
        founder.call(Request::OnboardingStatus).await.unwrap()["community"]["available"],
        1
    );
    let joined = guest
        .call(Request::CommunityAccept {
            invitation: grant["grant"].as_str().unwrap().into(),
            root: initial["root"].as_str().unwrap().into(),
        })
        .await
        .unwrap();
    assert_eq!(joined["members"].as_array().unwrap().len(), 2);
}
