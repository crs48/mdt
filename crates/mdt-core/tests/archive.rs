use anyhow::Result;
use mdt_core::{Document, Identity, Store, portable, proof};
use sha2::{Digest, Sha256};
use std::{fs, path::PathBuf};

fn evidence(store: &Store, id: &str) -> PathBuf {
    store
        .root()
        .join("library/proofs")
        .join(format!("{id}.proof"))
}

#[test]
fn compact_history_survives_rebuild_portable_export_and_withdrawal() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::open(dir.path())?;
    let original = store.publish("one".into(), None)?;
    let reply = store.publish("reply".into(), Some(original.id.clone()))?;
    let revision = store.revise(vec![original.id.clone()], "two".into(), vec![], None)?;
    let private = Document::create(store.identity(), "private", "local".into(), None, None)?;
    store.import_document(&private.to_markdown()?)?;
    let third_party = Document::create(
        &Identity::generate(),
        "elsewhere",
        "external".into(),
        None,
        None,
    )?;
    store.receive_public(&third_party)?;
    let before = store.public_page(0)?;
    let path = store.post_path(&original.id)?;
    let bytes = fs::read(&path)?;
    assert_eq!(hex::encode(Sha256::digest(&bytes)), original.id);
    assert!(Document::from_markdown(std::str::from_utf8(&bytes)?).is_err());
    assert_eq!(store.compact_proofs()?, 3);
    assert_eq!(store.compact_proofs()?, 0);
    assert_eq!(store.public_page(0)?.next, before.next);
    assert_eq!(store.get(&private.id)?.unwrap(), private);
    assert_eq!(store.get(&third_party.id)?.unwrap(), third_party);
    assert_eq!(fs::read(&path)?, bytes);
    let packed = store.get(&original.id)?.unwrap();
    assert_ne!(packed.signature, original.signature);
    assert_eq!(proof::position(&packed.signature)?.2, 3);
    assert_eq!(
        store.get(&reply.id)?.unwrap().metadata.reply_to.as_ref(),
        Some(&original.id)
    );
    assert_eq!(
        store.revision_history(&original.id, None)?.heads,
        vec![revision.id.clone()]
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let first = fs::metadata(evidence(&store, &original.id))?;
        assert_eq!(
            first.ino(),
            fs::metadata(evidence(&store, &reply.id))?.ino()
        );
        assert_eq!(first.len(), 3914 + 3 * 32);
    }
    let db = rusqlite::Connection::open(dir.path().join("mdt.sqlite"))?;
    assert_eq!(
        db.query_row(
            "SELECT max(length(json_extract(data,'$.signature'))) FROM posts",
            [],
            |r| r.get::<_, i64>(0)
        )?,
        0
    );
    drop(db);
    let export = dir.path().join("one.mdt.zip");
    store.export(&original.id, &export)?;
    assert_eq!(portable::load(&export)?.post, packed);
    drop(store);
    fs::remove_file(dir.path().join("mdt.sqlite"))?;
    let reopened = Store::open(dir.path())?;
    assert_eq!(reopened.get(&original.id)?.unwrap(), packed);
    reopened.withdraw(&original.id, "superseded".into())?;
    let updates = reopened.proof_updates(None, 0)?;
    assert_eq!(updates.len(), 1);
    assert_eq!(updates[0].ids, vec![reply.id]);
    assert_eq!(reopened.get(&original.id)?.unwrap(), packed);
    Ok(())
}

#[test]
fn bad_proofs_fail_before_compaction_or_cursor_advance() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let alice = Store::open(&dir.path().join("a"))?;
    let bob = Store::open(&dir.path().join("b"))?;
    let a = alice.publish("a".into(), None)?;
    let b = alice.publish("b".into(), None)?;
    bob.ingest_page("alice", 0, &alice.public_page(0)?)?;
    let saved = fs::read(evidence(&alice, &b.id))?;
    fs::write(evidence(&alice, &b.id), b"truncated")?;
    assert!(alice.compact_proofs().is_err());
    assert_eq!(alice.get(&a.id)?.unwrap(), a);
    fs::write(evidence(&alice, &b.id), saved)?;
    alice.compact_proofs()?;
    let mut updates = alice.proof_updates(None, 0)?;
    assert!(
        bob.ingest_proof_updates("alice", Some(&bob.identity().public_key()), &updates)
            .is_err()
    );
    updates[0].ids.reverse();
    assert!(bob.ingest_proof_updates("alice", None, &updates).is_err());
    assert_eq!(bob.proof_cursor("alice", None)?, 0);
    assert_eq!(bob.get(&a.id)?.unwrap(), a);
    updates[0].ids.reverse();
    bob.ingest_proof_updates("alice", None, &updates)?;
    assert_eq!(bob.get(&a.id)?, alice.get(&a.id)?);
    assert_eq!(bob.proof_cursor("alice", None)?, updates[0].seq);
    fs::remove_file(evidence(&bob, &a.id))?;
    assert!(bob.get(&a.id).is_err());
    assert!(!bob.rebuild_index()?.invalid.is_empty());
    assert!(bob.get(&a.id)?.is_none());
    assert_eq!(bob.get(&b.id)?, alice.get(&b.id)?);
    Ok(())
}

#[test]
fn auto_closes_a_full_batch() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::open(dir.path())?;
    for i in 0..128 {
        store.publish(format!("post {i}"), None)?;
    }
    let page = store.public_page(0)?;
    assert_eq!(page.posts.len(), 32);
    assert_eq!(proof::position(&page.posts[0].signature)?.2, 128);
    assert_eq!(
        fs::metadata(evidence(&store, &page.posts[0].id))?.len(),
        8010
    );
    assert_eq!(store.compact_proofs()?, 0);
    Ok(())
}

#[test]
fn portable_collections_share_one_proof_and_exclude_withdrawn_ids() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::open(&dir.path().join("src"))?;
    let a = store.publish("alpha".into(), None)?;
    let b = store.publish("beta".into(), None)?;
    let c = store.publish("gamma".into(), None)?;
    store.compact_proofs()?;
    store.withdraw(&b.id, "".into())?;
    for flat in [true, false] {
        let export = dir.path().join(format!("collection-{flat}"));
        store.export_collection(&export, flat, false)?;
        let packs = fs::read_dir(export.join("proofs"))?.collect::<std::io::Result<Vec<_>>>()?;
        assert_eq!(packs.len(), 1);
        let bytes = fs::read(packs[0].path())?;
        assert_eq!(bytes[0], 2);
        assert!(!bytes.windows(32).any(|w| hex::encode(w) == b.id));
        let reader = Store::open(&dir.path().join(format!("reader-{flat}")))?;
        let report = reader.import_collection(&export)?;
        assert!(report.diagnostics.invalid.is_empty());
        assert_eq!(reader.get(&a.id)?, store.get(&a.id)?);
        assert_eq!(reader.get(&c.id)?, store.get(&c.id)?);
        assert!(reader.get(&b.id)?.is_none());
        assert!(reader.public_page(0)?.posts.is_empty());
        fs::write(packs[0].path(), b"invalid")?;
        assert_eq!(
            reader.import_collection(&export)?.diagnostics.invalid.len(),
            2
        );
    }
    Ok(())
}

#[test]
fn aged_batches_close_at_eight_approved_posts_including_revisions() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::open(dir.path())?;
    let original = store.publish("original".into(), None)?;
    for i in 0..5 {
        store.publish(format!("post {i}"), None)?;
    }
    // Age the pending queue without trusting author-provided creation dates.
    let db = rusqlite::Connection::open(dir.path().join("mdt.sqlite"))?;
    db.execute(
        "UPDATE proof_members SET added=0 WHERE post_id=?",
        [&original.id],
    )?;
    drop(db);
    let imported = Document::create(store.identity(), "local", "import".into(), None, None)?;
    store.import_document(&imported.to_markdown()?)?;
    let unapproved = Document::create(store.identity(), "local", "replica".into(), None, None)?;
    store.receive_public(&unapproved)?;
    store.make_public(&imported.id)?;
    assert_eq!(store.get(&original.id)?.unwrap(), original);
    let revision = store.revise(vec![original.id.clone()], "updated".into(), vec![], None)?;
    let updates = store.proof_updates(None, 0)?;
    assert_eq!(updates.len(), 1);
    assert_eq!(updates[0].ids.len(), 8);
    assert!(updates[0].ids.contains(&imported.id));
    assert!(updates[0].ids.contains(&revision.id));
    assert!(!updates[0].ids.contains(&unapproved.id));
    assert_eq!(store.get(&unapproved.id)?.unwrap(), unapproved);
    Ok(())
}

#[test]
fn proof_refresh_joins_members_already_received_in_a_page() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let alice = Store::open(&dir.path().join("alice"))?;
    let bob = Store::open(&dir.path().join("bob"))?;
    let a = alice.publish("a".into(), None)?;
    let b = alice.publish("b".into(), None)?;
    bob.receive_public(&a)?;
    alice.compact_proofs()?;
    bob.receive_public(&alice.get(&b.id)?.unwrap())?;
    bob.ingest_proof_updates("alice", None, &alice.proof_updates(None, 0)?)?;
    let pack = fs::read(evidence(&bob, &a.id))?;
    assert_eq!(pack[0], 2);
    assert_eq!(pack, fs::read(evidence(&bob, &b.id))?);
    assert_eq!(bob.get(&a.id)?, alice.get(&a.id)?);
    assert_eq!(bob.get(&b.id)?, alice.get(&b.id)?);
    Ok(())
}

#[test]
fn even_the_author_cannot_replace_a_post_by_signing_a_different_batch() -> Result<()> {
    use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
    use mdt_core::ProofUpdate;

    let dir = tempfile::tempdir()?;
    let author = Store::open(&dir.path().join("author"))?;
    let replica = Store::open(&dir.path().join("replica"))?;
    let original = author.publish("original".into(), None)?;
    let other = author.publish("other".into(), None)?;
    replica.ingest_page("author", 0, &author.public_page(0)?)?;

    // Keep even the timestamp and nonce. Give the replacement a genuine
    // batch signature from the original author's two private keys.
    let mut edited = original.clone();
    edited.body = "edited".into();
    edited.id = hex::encode(Sha256::digest(edited.canonical_markdown()?));
    assert_ne!(edited.id, original.id);
    let ids = vec![edited.id.clone(), other.id.clone()];
    let batch = proof::sign_batch(author.identity(), &ids)?;
    edited.signature = proof::extract(&ids, &batch, 0)?;
    edited.verify()?;

    // A valid, differently addressed file at the old path must stop compaction.
    let path = author.post_path(&original.id)?;
    fs::write(&path, edited.to_markdown()?)?;
    assert!(author.compact_proofs().is_err());
    assert_eq!(author.get(&other.id)?.unwrap(), other);
    fs::write(&path, original.canonical_markdown()?)?;

    // A proof update cannot relabel a leaf. A correctly labelled update
    // cannot add a body or overwrite evidence for an ID outside its batch.
    let mut update = ProofUpdate {
        seq: 1,
        ids: vec![original.id.clone(), other.id.clone()],
        proof: URL_SAFE_NO_PAD.encode(batch),
    };
    let scope = Some(original.metadata.author.as_str());
    assert!(
        replica
            .ingest_proof_updates("author", scope, std::slice::from_ref(&update))
            .is_err()
    );
    assert_eq!(replica.proof_cursor("author", scope)?, 0);
    assert_eq!(replica.get(&other.id)?.unwrap(), other);
    update.ids = ids;
    replica.ingest_proof_updates("author", scope, &[update])?;
    assert!(replica.get(&edited.id)?.is_none());
    assert_eq!(replica.get(&original.id)?.unwrap(), original);

    // Even a genuine proof for the original ID cannot authorize different bytes.
    assert_eq!(author.compact_proofs()?, 2);
    let mut relabelled = author.get(&original.id)?.unwrap();
    relabelled.body = edited.body;
    assert!(replica.receive_public(&relabelled).is_err());
    assert_eq!(replica.get(&original.id)?.unwrap(), original);
    Ok(())
}

#[test]
fn first_seen_is_local_and_only_approved_public_files_can_be_witnessed() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::open(dir.path())?;
    let start = mdt_core::now();
    let imported = store
        .import_source_with_media(
            "Historical post".into(),
            mdt_core::Source {
                platform: "x".into(),
                account: "alice".into(),
                post_id: "1".into(),
                url: "https://example.com/post/1".into(),
                created_at: "2001-01-01".into(),
            },
            vec![],
            978307200,
        )?
        .unwrap();
    let seen = store.first_seen_at(&imported.id)?.unwrap();
    assert!(seen >= start && seen > imported.metadata.created_at);
    assert!(store.approved_public_post(&imported.id).is_err());
    store.make_public(&imported.id)?;
    assert_eq!(store.approved_public_post(&imported.id)?, imported);
    let replica = Document::create(store.identity(), "local", "no grant".into(), None, None)?;
    store.receive_public(&replica)?;
    assert!(store.approved_public_post(&replica.id).is_err());
    store.publish("another".into(), None)?;
    store.compact_proofs()?;
    assert_eq!(store.first_seen_at(&imported.id)?, Some(seen));
    drop(store);
    fs::remove_file(dir.path().join("mdt.sqlite"))?;
    let reopened = Store::open(dir.path())?;
    assert_eq!(reopened.first_seen_at(&imported.id)?, Some(seen));
    reopened.withdraw(&imported.id, "".into())?;
    assert!(reopened.approved_public_post(&imported.id).is_err());
    Ok(())
}
