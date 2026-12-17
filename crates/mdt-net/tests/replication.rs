use mdt_core::Store;
use mdt_net::{Node, decode_ticket};
use std::sync::Arc;

#[tokio::test]
async fn transfer_activity_tracks_sync_and_direct_fetch_without_idle_rows() -> anyhow::Result<()> {
    let a = tempfile::tempdir()?;
    let b = tempfile::tempdir()?;
    let source = Arc::new(Store::open(a.path())?);
    let post = source.publish("A public post".into(), None)?;
    let writer = Node::start(source, true).await?;
    let reader = Node::start(Arc::new(Store::open(b.path())?), true).await?;
    let ticket = writer.ticket()?;
    assert_eq!(reader.sync(&ticket).await?.received, 1);
    assert_eq!(reader.transfer_activity().transfers.len(), 1);
    assert_eq!(reader.sync(&ticket).await?.received, 0);
    assert_eq!(reader.transfer_activity().transfers.len(), 1);
    assert_eq!(reader.fetch(&ticket, &post.id).await?.0, post);
    let received = reader.transfer_activity();
    let sent = writer.transfer_activity();
    assert_eq!(received.transfers.len(), 2);
    assert_eq!(sent.transfers.len(), 2);
    for transfer in received.transfers.iter().chain(&sent.transfers) {
        let content = transfer.content.as_ref().unwrap();
        assert_eq!(content.author.as_ref(), Some(&post.metadata.name));
        assert_eq!(content.count, 1);
    }
    assert_eq!(received.downloaded_bytes, sent.uploaded_bytes);
    assert_eq!(
        received.downloaded_bytes,
        reader.transfer_status().traffic.downloaded_bytes
    );
    assert_eq!(
        sent.uploaded_bytes,
        writer.transfer_status().traffic.uploaded_bytes
    );
    assert_eq!(received.transfers[0].peer, received.transfers[1].peer);
    let json = serde_json::to_string(&received)?;
    for private in [&ticket, &post.id, &post.metadata.author] {
        assert!(!json.contains(private));
    }
    Ok(())
}

#[tokio::test]
async fn incompatible_readers_are_rejected_during_negotiation() -> anyhow::Result<()> {
    let root = tempfile::tempdir()?;
    let node = Node::start(Arc::new(Store::open(root.path())?), true).await?;
    let address = decode_ticket(&node.ticket()?)?.address;
    let probe = iroh::Endpoint::builder(iroh::endpoint::presets::Minimal)
        .relay_mode(iroh::RelayMode::Disabled)
        .bind()
        .await?;
    assert!(
        probe
            .connect(address.clone(), b"mdt/posts/3")
            .await
            .is_err()
    );
    let accepted = probe.connect(address, mdt_net::ALPN).await?;
    accepted.close(0u32.into(), b"protocol checked");
    probe.close().await;
    node.close().await;
    Ok(())
}

#[tokio::test]
async fn a_full_wire_budget_advances_the_cursor_and_round_trips() -> anyhow::Result<()> {
    use mdt_core::{document::MAX_FILE, proof::MAX_PROOF_TEXT};

    let a = tempfile::tempdir()?;
    let b = tempfile::tempdir()?;
    let source = Arc::new(Store::open(a.path())?);
    let replica = Arc::new(Store::open(b.path())?);
    // The fixed-length nonce and proof make it possible to fill the exact
    // byte allowance with escaped Markdown without exceeding the body limit.
    let first = source.publish("x".into(), None)?;
    let overhead = serde_json::to_vec(&first)?.len() - first.signature.len() - 1 + MAX_PROOF_TEXT;
    let room = MAX_FILE - overhead;
    let body = "\\".repeat(room / 2) + &"x".repeat(room % 2);
    let large = source.publish(body, None)?;
    let last = source.publish("next page".into(), None)?;
    let bytes = serde_json::to_vec(&large)?.len();
    assert!(bytes > 300 * 1024);
    assert_eq!(bytes - large.signature.len() + MAX_PROOF_TEXT, MAX_FILE);
    let page = source.public_page(0)?;
    assert_eq!(page.posts, [first]);
    assert!(page.more);
    let middle = source.public_page(page.next)?;
    assert_eq!(middle.posts.as_slice(), std::slice::from_ref(&large));
    assert!(middle.more && middle.next > page.next);
    let end = source.public_page(middle.next)?;
    assert_eq!(end.posts, [last]);
    assert!(!end.more);

    let writer = Node::start(source.clone(), true).await?;
    let reader = Node::start(replica.clone(), true).await?;
    let ticket = writer.ticket()?;
    let result = reader.sync(&ticket).await?;
    assert_eq!(result.received, 3);
    assert!(result.caught_up);
    assert_eq!(reader.sync(&ticket).await?.received, 0);
    assert_eq!(reader.fetch(&ticket, &large.id).await?.0, large);
    assert_eq!(replica.get(&large.id)?.unwrap(), large);
    reader.close().await;
    writer.close().await;
    Ok(())
}

#[tokio::test]
async fn mobile_downloads_on_battery_and_only_seeds_on_powered_wifi() {
    use mdt_net::{
        device::{Conditions, Connection, DeviceMonitor},
        seeding::{Config, Mode, Network, Power},
    };
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let desktop_store = Arc::new(Store::open(a.path()).unwrap());
    let phone_store = Arc::new(Store::open(b.path()).unwrap());
    let desktop_post = desktop_store
        .publish("Fetch while unplugged".into(), None)
        .unwrap();
    let phone_post = phone_store
        .publish("Written on a phone".into(), None)
        .unwrap();
    let device = Arc::new(DeviceMonitor::new(true));
    let good = Conditions {
        power: Power::External,
        connection: Connection::Wifi,
        expensive: false,
        constrained: false,
        low_power: false,
        foreground: true,
    };
    device.observe(Conditions {
        power: Power::Battery,
        ..good
    });
    let desktop = Node::start(desktop_store, true).await.unwrap();
    let phone = Node::start_with_device(phone_store, true, device.clone())
        .await
        .unwrap();
    phone
        .configure_seeding(Config {
            mode: Mode::Full,
            network: Network::Unmetered,
        })
        .await
        .unwrap();
    assert_eq!(
        phone
            .fetch(&desktop.ticket().unwrap(), &desktop_post.id)
            .await
            .unwrap()
            .0,
        desktop_post
    );
    assert!(
        desktop
            .fetch(&phone.ticket().unwrap(), &phone_post.id)
            .await
            .is_err()
    );
    device.observe(good);
    assert_eq!(
        desktop
            .fetch(&phone.ticket().unwrap(), &phone_post.id)
            .await
            .unwrap()
            .0,
        phone_post
    );
    // A native policy change also closes an already-established serving session.
    let probe = iroh::Endpoint::builder(iroh::endpoint::presets::Minimal)
        .relay_mode(iroh::RelayMode::Disabled)
        .bind()
        .await
        .unwrap();
    let connection = probe
        .connect(
            decode_ticket(&phone.ticket().unwrap()).unwrap().address,
            mdt_net::ALPN,
        )
        .await
        .unwrap();
    let (mut send, mut recv) = connection.open_bi().await.unwrap();
    send.write_all(br#"{"request":"pull","after":0}"#)
        .await
        .unwrap();
    send.finish().unwrap();
    recv.read_to_end(mdt_core::store::MAX_SYNC_FRAME)
        .await
        .unwrap();
    device.observe(Conditions {
        connection: Connection::Cellular,
        ..good
    });
    assert!(
        desktop
            .fetch(&phone.ticket().unwrap(), &phone_post.id)
            .await
            .is_err()
    );
    tokio::time::timeout(std::time::Duration::from_secs(5), connection.closed())
        .await
        .expect("paused mobile must close established serving connections");
    probe.close().await;
    device.observe(Conditions {
        foreground: false,
        ..good
    });
    assert!(
        desktop
            .fetch(&phone.ticket().unwrap(), &phone_post.id)
            .await
            .is_err()
    );
    // Foreground downloads and local publication do not depend on eligibility to seed.
    device.observe(Conditions {
        power: Power::Battery,
        ..good
    });
    assert_eq!(
        phone
            .fetch(&desktop.ticket().unwrap(), &desktop_post.id)
            .await
            .unwrap()
            .0,
        desktop_post
    );
    phone.close().await;
    desktop.close().await;
}

#[tokio::test]
async fn withdrawal_replicates_without_erasing_replicas_or_serving_withdrawn_content() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let c = tempfile::tempdir().unwrap();
    let author = Arc::new(Store::open(a.path()).unwrap());
    let reader = Arc::new(Store::open(b.path()).unwrap());
    let newcomer = Arc::new(Store::open(c.path()).unwrap());
    let original = author
        .publish("Replicated before withdrawal".into(), None)
        .unwrap();
    let source_node = Node::start(author.clone(), true).await.unwrap();
    let reader_node = Node::start(reader.clone(), true).await.unwrap();
    let ticket = source_node.ticket().unwrap();
    assert_eq!(reader_node.sync(&ticket).await.unwrap().received, 1);
    let (withdrawal, _) = author.withdraw(&original.id, String::new()).unwrap();
    assert_eq!(reader_node.sync(&ticket).await.unwrap().received, 1);
    assert!(reader.is_withdrawn(&original.id).unwrap());
    assert_eq!(reader.get(&original.id).unwrap(), Some(original.clone()));
    assert!(reader.feed(None, false, None).unwrap().posts.is_empty());
    assert!(reader_node.fetch(&ticket, &original.id).await.is_err());
    let new_node = Node::start(newcomer.clone(), true).await.unwrap();
    assert_eq!(new_node.sync(&ticket).await.unwrap().received, 1);
    assert_eq!(newcomer.get(&withdrawal.id).unwrap(), Some(withdrawal));
    assert!(newcomer.get(&original.id).unwrap().is_none());
    // An old peer later sending the body cannot undo the withdrawal.
    newcomer.receive_public(&original).unwrap();
    assert!(newcomer.feed(None, false, None).unwrap().posts.is_empty());
    new_node.close().await;
    reader_node.close().await;
    source_node.close().await;
}

#[tokio::test]
async fn peers_resolve_revisions_received_before_their_original_and_preserve_history() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let author = Arc::new(Store::open(a.path()).unwrap());
    let reader = Arc::new(Store::open(b.path()).unwrap());
    let root = author.publish("Original over QUIC".into(), None).unwrap();
    let revision = author
        .revise(
            vec![root.id.clone()],
            "Revised over QUIC".into(),
            vec![],
            None,
        )
        .unwrap();
    reader.receive_public(&revision).unwrap();
    assert!(reader.feed(None, false, None).unwrap().posts.is_empty());
    let source_node = Node::start(author, true).await.unwrap();
    let reader_node = Node::start(reader.clone(), true).await.unwrap();
    let result = reader_node
        .sync(&source_node.ticket().unwrap())
        .await
        .unwrap();
    assert_eq!(result.received, 1);
    assert_eq!(
        reader.revision_history(&root.id, None).unwrap().heads,
        vec![revision.id.clone()]
    );
    assert_eq!(reader.feed(None, false, None).unwrap().posts[0], revision);
    assert_eq!(reader.get(&root.id).unwrap().unwrap(), root);
    source_node.close().await;
    reader_node.close().await;
}

#[tokio::test]
async fn full_media_batch_reports_files_left_for_the_next_sync() -> anyhow::Result<()> {
    use mdt_net::seeding::{Config, Mode, Network};

    let a = tempfile::tempdir()?;
    let b = tempfile::tempdir()?;
    let source = Arc::new(Store::open(a.path())?);
    let reader = Arc::new(Store::open(b.path())?);
    // 105 distinct small files exceed the candidate limit but fit the byte budget.
    for post in 0..5 {
        let mut attachments = Vec::new();
        for file in 0..21 {
            let path = a.path().join(format!("{post}-{file}.txt"));
            std::fs::write(&path, format!("File {post}-{file}"))?;
            attachments.push(source.blobs().import(&path)?);
        }
        source.publish_with_attachments(format!("Post {post}"), None, attachments)?;
    }
    source.set_setting(
        "seeding_config",
        &serde_json::to_string(&Config {
            mode: Mode::Full,
            network: Network::Unmetered,
        })?,
    )?;
    let writer = Node::start(source, true).await?;
    let receiver = Node::start(reader.clone(), true).await?;
    let ticket = writer.ticket()?;

    let first = receiver.sync(&ticket).await?;
    assert!(first.caught_up);
    assert_eq!((first.received, first.media_received), (5, 100));
    assert_eq!(reader.missing_media()?.len(), 5);
    assert_eq!(first.media_pending, 5);

    let next = receiver.sync(&ticket).await?;
    assert!(next.caught_up);
    assert_eq!((next.received, next.media_received), (0, 5));
    assert_eq!(next.media_pending, 0);
    assert!(reader.missing_media()?.is_empty());
    receiver.close().await;
    writer.close().await;
    Ok(())
}

#[tokio::test]
async fn unavailable_media_does_not_starve_other_files_on_the_same_peer() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let source = Arc::new(Store::open(a.path()).unwrap());
    let reader = Arc::new(Store::open(b.path()).unwrap());
    for (name, content) in [("first.txt", "first file"), ("second.txt", "second file")] {
        let path = a.path().join(name);
        std::fs::write(&path, content).unwrap();
        source
            .publish_with_attachments(
                content.into(),
                None,
                vec![source.blobs().import(&path).unwrap()],
            )
            .unwrap();
    }
    reader
        .ingest_page("staged-text", 0, &source.public_page(0).unwrap())
        .unwrap();
    let first = reader.missing_media().unwrap().remove(0);
    std::fs::remove_file(source.blobs().path(&first.hash).unwrap()).unwrap();
    let source_node = Node::start(source, true).await.unwrap();
    let reader_node = Node::start(reader.clone(), true).await.unwrap();
    let result = reader_node
        .sync(&source_node.ticket().unwrap())
        .await
        .unwrap();
    assert_eq!(result.media_received, 1);
    assert_eq!(result.media_pending, 1);
    assert_eq!(reader.missing_media().unwrap(), vec![first]);
    let transfers = reader_node.transfer_activity();
    let interrupted = transfers
        .transfers
        .iter()
        .find(|t| t.state == mdt_net::activity::State::Interrupted)
        .unwrap();
    assert!(reader_node.transfer_media_hash(interrupted.id).is_none());
    let complete = transfers
        .transfers
        .iter()
        .find(|t| {
            t.kind == mdt_net::activity::Kind::Media
                && t.state == mdt_net::activity::State::Complete
        })
        .unwrap();
    assert!(reader_node.transfer_media_hash(complete.id).is_some());
    source_node.close().await;
    reader_node.close().await;
}

#[tokio::test]
async fn posts_remain_available_from_a_replica_when_author_is_offline() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let c = tempfile::tempdir().unwrap();
    let alice = Arc::new(Store::open(a.path()).unwrap());
    let bob = Arc::new(Store::open(b.path()).unwrap());
    let charlie = Arc::new(Store::open(c.path()).unwrap());
    for i in 0..65 {
        alice
            .publish(format!("Signed offline post {i}"), None)
            .unwrap();
    }
    let media_file = a.path().join("hello.txt");
    std::fs::write(&media_file, b"Portable peer-to-peer media").unwrap();
    let attachment = alice.blobs().import(&media_file).unwrap();
    let media_post = alice
        .publish_with_attachments(
            "A file travels with this post".into(),
            None,
            vec![attachment.clone()],
        )
        .unwrap();
    let node_a = Node::start(alice.clone(), true).await.unwrap();
    let node_b = Node::start(bob.clone(), true).await.unwrap();
    let node_c = Node::start(charlie.clone(), true).await.unwrap();
    let ticket = node_a.ticket().unwrap();
    assert!(decode_ticket(&format!("{ticket}garbage")).is_err());
    let result = node_b.sync(&ticket).await.unwrap();
    assert_eq!(result.received, 66);
    assert_eq!(result.media_received, 1);
    assert_eq!(result.media_pending, 0);
    assert_eq!(node_b.sync(&ticket).await.unwrap().received, 0);
    node_a.close().await;
    // Default synchronization must not transitively copy Bob's replicas.
    assert_eq!(
        node_c
            .sync(&node_b.ticket().unwrap())
            .await
            .unwrap()
            .received,
        0
    );
    let result = node_c
        .sync_author(&node_b.ticket().unwrap(), &alice.identity().public_key())
        .await
        .unwrap();
    assert_eq!(result.received, 66);
    assert_eq!(result.media_received, 1);
    assert_eq!(
        std::fs::read(charlie.blobs().path(&attachment.hash).unwrap()).unwrap(),
        b"Portable peer-to-peer media"
    );
    assert_eq!(charlie.get(&media_post.id).unwrap().unwrap(), media_post);
    for post in charlie.feed(None, false, None).unwrap().posts {
        post.verify().unwrap();
        assert_eq!(post.metadata.author, alice.identity().public_key());
    }
    node_b.close().await;
    node_c.close().await;
}

#[tokio::test]
async fn targeted_fetch_downloads_only_requested_public_post_and_media() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let source = Arc::new(Store::open(a.path()).unwrap());
    let reader = Arc::new(Store::open(b.path()).unwrap());
    let path = a.path().join("file.txt");
    std::fs::write(&path, "signed attachment").unwrap();
    let attachment = source.blobs().import(&path).unwrap();
    let post = source
        .publish_with_attachments("Requested".into(), None, vec![attachment.clone()])
        .unwrap();
    let unrelated = source.publish("Unrelated".into(), None).unwrap();
    let private = mdt_core::Document::create(
        &mdt_core::Identity::generate(),
        "Other",
        "Private imported post".into(),
        None,
        None,
    )
    .unwrap();
    source
        .import_document(&private.to_markdown().unwrap())
        .unwrap();
    let a = Node::start(source, true).await.unwrap();
    let b = Node::start(reader.clone(), true).await.unwrap();
    let (received, count) = b.fetch(&a.ticket().unwrap(), &post.id).await.unwrap();
    assert_eq!(received, post);
    assert_eq!(count, 1);
    assert!(reader.blobs().available(&attachment));
    assert!(reader.get(&unrelated.id).unwrap().is_none());
    assert!(b.fetch(&a.ticket().unwrap(), &private.id).await.is_err());
    a.close().await;
    b.close().await;
}

#[tokio::test]
async fn runtime_seeding_policy_rejects_large_transfers_and_off_mode() {
    use mdt_net::seeding::{Config, Mode, Network};
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let source = Arc::new(Store::open(a.path()).unwrap());
    let reader = Arc::new(Store::open(b.path()).unwrap());
    let file = a.path().join("large.bin");
    std::fs::write(&file, vec![42u8; 9 * 1024 * 1024]).unwrap();
    let attachment = source.blobs().import(&file).unwrap();
    let post = source
        .publish_with_attachments("Large payload".into(), None, vec![attachment.clone()])
        .unwrap();
    let server = Node::start(source.clone(), true).await.unwrap();
    let client = Node::start(reader.clone(), true).await.unwrap();
    server
        .configure_seeding(Config {
            mode: Mode::Light,
            network: Network::Unmetered,
        })
        .await
        .unwrap();
    let (received, media) = client
        .fetch(&server.ticket().unwrap(), &post.id)
        .await
        .unwrap();
    assert_eq!(received, post);
    assert_eq!(media, 0);
    assert!(!reader.blobs().available(&attachment));
    server
        .configure_seeding(Config {
            mode: Mode::Off,
            network: Network::Unmetered,
        })
        .await
        .unwrap();
    assert!(
        client
            .fetch(&server.ticket().unwrap(), &post.id)
            .await
            .is_err()
    );
    server.close().await;
    client.close().await;
    // Settings survive process/node restarts.
    let restarted = Node::start(source, true).await.unwrap();
    assert_eq!(restarted.seeding_status().config.mode, Mode::Off);
    restarted.close().await;
}

#[tokio::test]
async fn scoped_sync_rejects_unrelated_posts_without_advancing_cursor() {
    use iroh::{Endpoint, endpoint::presets};
    use mdt_core::{Document, Identity, store::SyncPage};
    use mdt_net::{ALPN, PeerInfo, encode_ticket};
    let root = tempfile::tempdir().unwrap();
    let reader = Arc::new(Store::open(root.path()).unwrap());
    let client = Node::start(reader.clone(), true).await.unwrap();
    let impostor = Endpoint::builder(presets::Minimal)
        .relay_mode(iroh::RelayMode::Disabled)
        .clear_ip_transports()
        .bind_addr("127.0.0.1:0")
        .unwrap()
        .alpns(vec![ALPN.to_vec()])
        .bind()
        .await
        .unwrap();
    let identity = Identity::generate();
    let info = PeerInfo {
        address: impostor.addr(),
        author: identity.public_key(),
        name: "Fixture".into(),
        epoch: "0".repeat(32),
    };
    let cursor = format!("{}:{}:author:{}", info.address.id, info.epoch, info.author);
    let ticket = encode_ticket(&identity, info).unwrap();
    let unrelated = Document::create(
        &Identity::generate(),
        "Other",
        "Unrequested data".into(),
        None,
        None,
    )
    .unwrap();
    let id = unrelated.id.clone();
    let endpoint = impostor.clone();
    let server = tokio::spawn(async move {
        let connection = endpoint.accept().await.unwrap().await.unwrap();
        let (mut send, mut recv) = connection.accept_bi().await.unwrap();
        let request: serde_json::Value =
            serde_json::from_slice(&recv.read_to_end(1024).await.unwrap()).unwrap();
        assert_eq!(request["request"], "pull_author");
        send.write_all(
            &serde_json::to_vec(&SyncPage {
                posts: vec![unrelated],
                next: 1,
                more: false,
            })
            .unwrap(),
        )
        .await
        .unwrap();
        send.finish().unwrap();
        let _ = connection.closed().await;
    });
    let error = client.sync(&ticket).await.unwrap_err();
    assert!(error.to_string().contains("outside requested author"));
    assert!(reader.get(&id).unwrap().is_none());
    assert_eq!(reader.peer_cursor(&cursor).unwrap(), 0);
    client.close().await;
    impostor.close().await;
    server.await.unwrap();
}

#[tokio::test]
async fn long_form_articles_and_more_than_eight_inline_files_replicate_over_quic() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let source = Arc::new(Store::open(a.path()).unwrap());
    let reader = Arc::new(Store::open(b.path()).unwrap());
    let attachments = (0..9)
        .map(|i| {
            let path = a.path().join(format!("image-{i}.png"));
            std::fs::write(&path, [i; 32]).unwrap();
            source.blobs().import(&path).unwrap()
        })
        .collect();
    let article = source
        .publish_with_attachments(
            format!("# A long article\n\n{}", "Paragraph.\n\n".repeat(4000)),
            None,
            attachments,
        )
        .unwrap();
    let author_node = Node::start(source, true).await.unwrap();
    let reader_node = Node::start(reader.clone(), true).await.unwrap();
    let result = reader_node
        .sync(&author_node.ticket().unwrap())
        .await
        .unwrap();
    assert_eq!((result.received, result.media_received), (1, 9));
    assert_eq!(reader.get(&article.id).unwrap(), Some(article));
    reader_node.close().await;
    author_node.close().await;
}

#[tokio::test]
async fn replication_preserves_canonical_file_and_portable_proof() {
    let bytes = include_str!("../../mdt-core/tests/fixtures/sealed-post.mdt");
    let post = mdt_core::Document::from_markdown(bytes).unwrap();
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let source = Arc::new(Store::open(a.path()).unwrap());
    let replica = Arc::new(Store::open(b.path()).unwrap());
    source.receive_public(&post).unwrap();
    let serving = Node::start(source, true).await.unwrap();
    let receiving = Node::start(replica.clone(), true).await.unwrap();
    receiving
        .sync_author(&serving.ticket().unwrap(), &post.metadata.author)
        .await
        .unwrap();
    assert_eq!(
        std::fs::read(replica.post_path(&post.id).unwrap()).unwrap(),
        post.canonical_markdown().unwrap().as_bytes()
    );
    assert_eq!(
        replica
            .get(&post.id)
            .unwrap()
            .unwrap()
            .to_markdown()
            .unwrap(),
        bytes
    );
    assert_eq!(
        receiving
            .fetch(&serving.ticket().unwrap(), &post.id)
            .await
            .unwrap()
            .0,
        post
    );
    receiving.close().await;
    serving.close().await;
}

#[tokio::test]
async fn a_replica_requires_a_complete_public_transfer_before_serving_matching_local_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let author = Arc::new(Store::open(&dir.path().join("author")).unwrap());
    let replica = Arc::new(Store::open(&dir.path().join("replica")).unwrap());
    let reader = Arc::new(Store::open(&dir.path().join("reader")).unwrap());
    let file = dir.path().join("local.txt");
    std::fs::write(&file, b"Synthetic file").unwrap();
    let attachment = author.blobs().import(&file).unwrap();
    let post = author
        .publish_with_attachments("Post".into(), None, vec![attachment.clone()])
        .unwrap();
    replica.blobs().import(&file).unwrap();
    replica.receive_public(&post).unwrap();

    let source = Node::start(author, true).await.unwrap();
    let relay = Node::start(replica.clone(), true).await.unwrap();
    let client = Node::start(reader.clone(), true).await.unwrap();
    let relay_ticket = relay.ticket().unwrap();
    let (found, files) = client.fetch(&relay_ticket, &post.id).await.unwrap();
    assert_eq!(found, post);
    assert_eq!(files, 0);
    assert!(!reader.blobs().available(&attachment));

    let result = relay.sync(&source.ticket().unwrap()).await.unwrap();
    assert_eq!((result.received, result.media_received), (0, 1));
    assert!(replica.public_media_available(&attachment).unwrap());
    source.close().await;
    let found = client.fetch_from(&[relay_ticket], &post.id).await.unwrap();
    assert_eq!(found.media_received, 1);
    assert!(reader.open_public_media(&attachment.hash).is_ok());
    relay.close().await;
    client.close().await;
}

#[tokio::test]
async fn compaction_reaches_idle_and_new_replicas_without_republishing() -> anyhow::Result<()> {
    let a = tempfile::tempdir()?;
    let b = tempfile::tempdir()?;
    let c = tempfile::tempdir()?;
    let author = Arc::new(Store::open(a.path())?);
    let replica = Arc::new(Store::open(b.path())?);
    let newcomer = Arc::new(Store::open(c.path())?);
    let posts = (0..8)
        .map(|i| author.publish(format!("Page member {i}"), None))
        .collect::<anyhow::Result<Vec<_>>>()?;
    let serving = Node::start(author.clone(), true).await?;
    let reader = Node::start(replica.clone(), true).await?;
    let fresh = Node::start(newcomer.clone(), true).await?;
    let ticket = serving.ticket()?;
    assert_eq!(reader.sync(&ticket).await?.received, posts.len());
    let initial = reader.transfer_status().traffic.downloaded_bytes;
    let page = reader.transfer_activity();
    let preview = page.transfers[0].content.as_ref().unwrap();
    assert_eq!(preview.count, posts.len());
    assert_eq!(preview.excerpt.as_deref(), Some("Page member 0"));

    assert_eq!(author.compact_proofs()?, posts.len());
    let update = reader.sync(&ticket).await?;
    assert!(update.caught_up);
    assert_eq!(update.received, 0);
    let updated = reader.transfer_status().traffic.downloaded_bytes;
    assert!(updated > initial && updated - initial < initial / 2);
    let proofs = reader.transfer_activity();
    assert_eq!(proofs.transfers[0].kind, mdt_net::activity::Kind::Proofs);
    assert!(proofs.transfers[0].content.is_none());
    assert_eq!(proofs.transfers[0].bytes, updated - initial);
    assert_eq!(proofs.downloaded_bytes, updated);
    for original in &posts {
        let archived = replica.get(&original.id)?.unwrap();
        archived.verify()?;
        assert_eq!(archived.id, original.id);
        assert_ne!(archived.signature, original.signature);
        assert_eq!(
            archived.signature,
            author.get(&original.id)?.unwrap().signature
        );
    }
    assert_eq!(reader.sync(&ticket).await?.received, 0);
    assert_eq!(reader.transfer_status().traffic.downloaded_bytes, updated);
    serving.close().await;

    // A replica can relay a compressed page with the author offline.
    let relay = reader.ticket()?;
    let author_id = author.identity().public_key();
    assert_eq!(
        fresh.sync_author(&relay, &author_id).await?.received,
        posts.len()
    );
    // Includes *all* payload traffic. Replaying the proofs immediately after
    // the initial compact page would push this short fixture above a third.
    assert!(fresh.transfer_status().traffic.downloaded_bytes < initial / 3);
    for original in &posts {
        let received = newcomer.get(&original.id)?.unwrap();
        received.verify()?;
        assert_eq!(
            received.signature,
            replica.get(&original.id)?.unwrap().signature
        );
    }
    // A prior singleton fetch must not be skipped by the fresh-page watermark.
    let d = tempfile::tempdir()?;
    let partial = Arc::new(Store::open(d.path())?);
    partial.receive_public(&posts[0])?;
    let resumed = Node::start(partial.clone(), true).await?;
    assert_eq!(
        resumed.sync_author(&relay, &author_id).await?.received,
        posts.len() - 1
    );
    assert_eq!(
        partial.get(&posts[0].id)?.unwrap().signature,
        replica.get(&posts[0].id)?.unwrap().signature
    );
    resumed.close().await;
    fresh.close().await;
    reader.close().await;
    Ok(())
}
