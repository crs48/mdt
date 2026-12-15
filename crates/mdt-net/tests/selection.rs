use mdt_core::Store;
use mdt_net::{
    Node, PeerInfo, decode_ticket, encode_ticket,
    seeding::{Config, Mode, Network},
};
use std::{sync::Arc, time::Duration};

#[tokio::test]
async fn one_light_provider_can_supply_parallel_attachments() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let source = Arc::new(Store::open(a.path()).unwrap());
    let target = Arc::new(Store::open(b.path()).unwrap());
    let attachments: Vec<_> = (0..4)
        .map(|i| {
            let path = a.path().join(format!("file-{i}.txt"));
            std::fs::write(&path, vec![b'a' + i; 128 * 1024]).unwrap();
            source.blobs().import(&path).unwrap()
        })
        .collect();
    let post = source
        .publish_with_attachments(
            "One source, several files".into(),
            None,
            attachments.clone(),
        )
        .unwrap();
    let serving = Node::start(source, true).await.unwrap();
    assert_eq!(serving.seeding_status().limits.connections, 2);
    let reader = Node::start(target.clone(), true).await.unwrap();
    let result = reader
        .fetch_from(&[serving.ticket().unwrap()], &post.id)
        .await
        .unwrap();
    assert_eq!(result.media_received, 4);
    for activity in [reader.transfer_activity(), serving.transfer_activity()] {
        assert_eq!(activity.active_peers, 0);
        assert_eq!(activity.transfers.len(), 5);
        assert_eq!(activity.transfers[4].kind, mdt_net::activity::Kind::Posts);
        for transfer in &activity.transfers[..4] {
            assert_eq!(transfer.kind, mdt_net::activity::Kind::Media);
            assert_eq!(transfer.total_bytes, Some(128 * 1024));
            assert_eq!(transfer.bytes, 128 * 1024);
            assert_eq!(transfer.state, mdt_net::activity::State::Complete);
            let content = transfer.content.as_ref().unwrap();
            assert_eq!(content.author.as_ref(), Some(&post.metadata.name));
            assert_eq!(
                content.excerpt.as_deref(),
                Some("One source, several files")
            );
            assert_eq!(content.mime.as_deref(), Some("text/plain"));
            assert!(content.filename.as_deref().unwrap().starts_with("file-"));
        }
    }
    assert!(
        attachments
            .iter()
            .all(|item| target.blobs().available(item))
    );
    reader.close().await;
    serving.close().await;
}

#[tokio::test]
async fn selected_fetch_repairs_complementary_media_and_retains_accounting() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let c = tempfile::tempdir().unwrap();
    let author = Arc::new(Store::open(a.path()).unwrap());
    let replica = Arc::new(Store::open(b.path()).unwrap());
    let reader = Arc::new(Store::open(c.path()).unwrap());
    let mut media = Vec::new();
    for (name, value) in [("one.txt", b'a'), ("two.txt", b'b')] {
        let path = a.path().join(name);
        std::fs::write(&path, vec![value; 65536]).unwrap();
        media.push(author.blobs().import(&path).unwrap());
    }
    let post = author
        .publish_with_attachments("Public peer-selection fixture".into(), None, media.clone())
        .unwrap();
    let source = Node::start(author.clone(), true).await.unwrap();
    let backup = Node::start(replica.clone(), true).await.unwrap();
    backup.sync(&source.ticket().unwrap()).await.unwrap();
    assert!(source.transfer_status().selection_ratio_milli > 1000);
    assert!(backup.transfer_status().selection_ratio_milli < 1000);
    backup
        .configure_seeding(Config {
            mode: Mode::Full,
            network: Network::Unmetered,
        })
        .await
        .unwrap();
    // Each replica has a different half of the media. A first successful post
    // response must not prevent the downloader from using the other replica.
    std::fs::remove_file(author.blobs().path(&media[1].hash).unwrap()).unwrap();
    std::fs::remove_file(replica.blobs().path(&media[0].hash).unwrap()).unwrap();
    let destination = Node::start(reader.clone(), true).await.unwrap();
    let tickets = vec![
        source.ticket().unwrap(),
        backup.ticket().unwrap(),
        backup.ticket().unwrap(),
        "invalid".into(),
    ];
    let result = destination.fetch_from(&tickets, &post.id).await.unwrap();
    assert_eq!(result.post, post);
    assert_eq!(result.media_received, 2);
    assert_eq!(result.selection.candidates.len(), 2); // endpoint deduplication
    assert_eq!(
        result
            .selection
            .media_peers
            .iter()
            .collect::<std::collections::HashSet<_>>()
            .len(),
        2
    );
    assert!(media.iter().all(|item| reader.blobs().available(item)));
    let backup_id = decode_ticket(&backup.ticket().unwrap())
        .unwrap()
        .address
        .id
        .to_string();
    assert!(
        result
            .selection
            .candidates
            .iter()
            .any(|peer| peer.endpoint == backup_id && peer.dedicated)
    );
    // Local text can still use peers to repair missing media.
    std::fs::remove_file(reader.blobs().path(&media[0].hash).unwrap()).unwrap();
    let repaired = destination.fetch_from(&tickets, &post.id).await.unwrap();
    assert_eq!(repaired.media_received, 1);
    assert!(repaired.selection.document_peer.is_none());
    let downloaded = destination.transfer_status().traffic.downloaded_bytes;
    assert!(downloaded >= 3 * 65536);
    destination.close().await;
    let restarted = Node::start(reader, true).await.unwrap();
    assert!(restarted.transfer_activity().transfers.is_empty());
    assert_eq!(restarted.transfer_activity().downloaded_bytes, 0);
    assert_eq!(
        restarted.transfer_status().traffic.downloaded_bytes,
        downloaded
    );
    restarted.close().await;
    source.close().await;
    backup.close().await;
}

#[tokio::test]
async fn unsupported_or_invalid_hints_do_not_block_legacy_public_data() {
    for invalid_hint in [false, true] {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let store = Store::open(a.path()).unwrap();
        let post = store
            .publish("Legacy serving remains available".into(), None)
            .unwrap();
        let mut alpns = vec![mdt_net::ALPN.to_vec()];
        if invalid_hint {
            alpns.push(mdt_net::selection::ALPN.to_vec());
        }
        let endpoint = iroh::Endpoint::builder(iroh::endpoint::presets::Minimal)
            .relay_mode(iroh::RelayMode::Disabled)
            .clear_ip_transports()
            .bind_addr("127.0.0.1:0")
            .unwrap()
            .alpns(alpns)
            .bind()
            .await
            .unwrap();
        let ticket = encode_ticket(
            store.identity(),
            PeerInfo {
                address: endpoint.addr(),
                author: store.identity().public_key(),
                name: "Legacy".into(),
                epoch: "a".repeat(32),
            },
        )
        .unwrap();
        let server = endpoint.clone();
        let expected = post.clone();
        let task = tokio::spawn(async move {
            while let Some(incoming) = server.accept().await {
                let Ok(connection) = incoming.await else {
                    continue;
                };
                let (mut send, mut recv) = connection.accept_bi().await.unwrap();
                recv.read_to_end(1024).await.unwrap();
                let data = if connection.alpn() == mdt_net::selection::ALPN {
                    br#"{"has_post":true,"ratio_milli":65000,"dedicated":false}"#.to_vec()
                } else {
                    serde_json::to_vec(&Some(&expected)).unwrap()
                };
                send.write_all(&data).await.unwrap();
                send.finish().unwrap();
                let _ = send.stopped().await;
                if connection.alpn() == mdt_net::ALPN {
                    break;
                }
            }
        });
        let reader = Node::start(Arc::new(Store::open(b.path()).unwrap()), true)
            .await
            .unwrap();
        let result = tokio::time::timeout(
            Duration::from_secs(5),
            reader.fetch_from(&[ticket], &post.id),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(result.post, post);
        assert_eq!(result.selection.candidates[0].ratio_milli, None);
        reader.close().await;
        endpoint.close().await;
        task.await.unwrap();
    }
}

#[tokio::test]
async fn off_and_withdrawn_sources_are_never_admitted_by_a_low_ratio() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(a.path()).unwrap());
    let post = store.publish("Withdraw this".into(), None).unwrap();
    let source = Node::start(store.clone(), true).await.unwrap();
    let reader = Node::start(Arc::new(Store::open(b.path()).unwrap()), true)
        .await
        .unwrap();
    store.withdraw(&post.id, String::new()).unwrap();
    assert!(
        reader
            .fetch_from(&[source.ticket().unwrap()], &post.id)
            .await
            .is_err()
    );
    source
        .configure_seeding(Config {
            mode: Mode::Off,
            network: Network::Unmetered,
        })
        .await
        .unwrap();
    assert!(
        tokio::time::timeout(
            Duration::from_secs(5),
            reader.fetch_from(&[source.ticket().unwrap()], &post.id)
        )
        .await
        .unwrap()
        .is_err()
    );
    source.close().await;
    reader.close().await;
}
