use mdt_core::Store;
use mdt_net::Node;
use std::sync::Arc;

#[tokio::test]
async fn peers_exchange_membership_and_seeding_credit_without_tracker() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let source = Arc::new(Store::open(a.path()).unwrap());
    let reader = Arc::new(Store::open(b.path()).unwrap());
    source.community_found().unwrap();
    let invite = source
        .community_invite(&reader.identity().membership_key())
        .unwrap();
    reader
        .community_accept(&invite, &source.identity().membership_key())
        .unwrap();
    source.publish("Public post".into(), None).unwrap();
    let first = Node::start(source.clone(), true).await.unwrap();
    let second = Node::start(reader.clone(), true).await.unwrap();
    assert_eq!(
        second
            .sync(&first.ticket().unwrap())
            .await
            .unwrap()
            .received,
        1
    );
    first.sync(&second.ticket().unwrap()).await.unwrap();
    let status = source.community_status().unwrap();
    assert_eq!(status.members.len(), 2);
    assert!(status.pending.is_empty());
    assert_eq!(status.contributors, 1);
    assert_eq!(reader.community_status().unwrap().contributors, 0);
    assert_eq!(
        second
            .sync(&first.ticket().unwrap())
            .await
            .unwrap()
            .received,
        0
    );
    first.sync(&second.ticket().unwrap()).await.unwrap();
    assert_eq!(source.community_status().unwrap().contributors, 1);
    first.close().await;
    second.close().await;
}
