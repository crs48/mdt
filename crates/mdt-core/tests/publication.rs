use mdt_core::{Attachment, Document, Identity, Store, store::SyncPage};
use std::{fs, io::Write};

const CONTENT: &[u8] = b"synthetic local attachment";

fn document(author: &Identity, media: &Attachment) -> Document {
    Document::create_with_attachments(
        author,
        "Author",
        "Signed post".into(),
        None,
        None,
        vec![media.clone()],
    )
    .unwrap()
}

#[test]
fn peers_cannot_promote_a_retained_import_through_single_or_batched_delivery() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    let path = dir.path().join("import.txt");
    fs::write(&path, CONTENT).unwrap();
    let media = store.blobs().import(&path).unwrap();
    let post = document(store.identity(), &media);
    store.import_document(&post.to_markdown().unwrap()).unwrap();
    assert!(store.media_available_for(&post.id, &media).unwrap());
    assert!(!store.receive_public(&post).unwrap());
    let other =
        Document::create(&Identity::generate(), "Peer", "Public".into(), None, None).unwrap();
    let page = SyncPage {
        posts: vec![post.clone(), other.clone()],
        next: 2,
        more: false,
    };
    assert_eq!(store.ingest_page("peer", 0, &page).unwrap(), 1);
    assert_eq!(store.peer_cursor("peer").unwrap(), 2);
    assert_eq!(store.rebuild_index().unwrap().public, 1);
    assert_eq!(store.public_page(0).unwrap().posts, [other]);
    assert!(store.public_attachment(&media.hash).unwrap().is_none());
    assert!(store.open_public_media(&media.hash).is_err());
    assert!(store.missing_media().unwrap().is_empty());
    assert!(store.deliveries().unwrap().is_empty());

    store.make_public(&post.id).unwrap();
    assert_eq!(store.rebuild_index().unwrap().public, 2);
    assert_eq!(
        store.public_attachment(&media.hash).unwrap(),
        Some(media.clone())
    );
    assert!(store.open_public_media(&media.hash).is_ok());
}

#[test]
fn a_public_reference_alone_cannot_use_a_local_blob_in_either_arrival_order() {
    for local_first in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let path = dir.path().join("draft.txt");
        fs::write(&path, CONTENT).unwrap();
        let author = Store::open(&dir.path().join("author")).unwrap();
        let media = author.blobs().import(&path).unwrap();
        let post = document(author.identity(), &media);
        if local_first {
            store.blobs().import(&path).unwrap();
        }
        assert!(store.receive_public(&post).unwrap());
        store.blobs().import(&path).unwrap();
        let adjacent = store
            .post_path(&post.id)
            .unwrap()
            .parent()
            .unwrap()
            .join("media")
            .join(&media.hash);
        assert!(!adjacent.exists());
        assert_eq!(store.organize_library().unwrap().missing_media, 1);
        assert!(!adjacent.exists());
        assert!(store.blobs().available(&media));
        assert!(!store.media_available_for(&post.id, &media).unwrap());
        assert!(store.public_attachment(&media.hash).unwrap().is_none());
        assert_eq!(store.missing_media().unwrap(), std::slice::from_ref(&media));

        // Even a local neighboring file isn't a public receipt.
        fs::copy(&path, &adjacent).unwrap();
        assert_eq!(store.rebuild_index().unwrap().missing_media, 1);
        let out = dir.path().join("mirror");
        let report = store.export_collection(&out, true, false).unwrap();
        assert_eq!((report.documents, report.missing_media), (1, 1));
        assert!(!out.join("media").join(&media.hash).exists());
        fs::remove_file(&adjacent).unwrap();

        let mut short = store.blobs().temporary().unwrap();
        short.write_all(b"partial").unwrap();
        assert!(store.receive_public_media(short, &media).is_err());
        let mut wrong = store.blobs().temporary().unwrap();
        wrong.write_all(&[0; CONTENT.len()]).unwrap();
        assert!(store.receive_public_media(wrong, &media).is_err());
        assert!(store.open_public_media(&media.hash).is_err());

        let mut complete = store.blobs().temporary().unwrap();
        complete.write_all(CONTENT).unwrap();
        store.receive_public_media(complete, &media).unwrap();
        assert_eq!(fs::read(&adjacent).unwrap(), CONTENT);
        assert!(store.missing_media().unwrap().is_empty());
        assert!(store.media_available_for(&post.id, &media).unwrap());
        drop(store);
        fs::remove_file(dir.path().join("mdt.sqlite")).unwrap();
        let store = Store::open(dir.path()).unwrap();
        assert!(store.open_public_media(&media.hash).is_ok());
        let out = dir.path().join("complete");
        assert_eq!(
            store
                .export_collection(&out, false, false)
                .unwrap()
                .missing_media,
            0
        );
    }
}

#[test]
fn publication_and_serving_verify_the_bytes_even_when_the_size_matches() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    let path = dir.path().join("attachment.txt");
    fs::write(&path, CONTENT).unwrap();
    let media = store.blobs().import(&path).unwrap();
    let post = document(store.identity(), &media);
    store.import_document(&post.to_markdown().unwrap()).unwrap();

    let cached = store.blobs().path(&media.hash).unwrap();
    fs::write(&cached, [0; CONTENT.len()]).unwrap();
    assert!(store.make_public(&post.id).is_err());
    assert!(store.public_page(0).unwrap().posts.is_empty());
    store.blobs().import(&path).unwrap();
    store.make_public(&post.id).unwrap();
    assert!(store.open_public_media(&media.hash).is_ok());
    fs::write(&cached, [0; CONTENT.len()]).unwrap();
    assert!(store.open_public_media(&media.hash).is_err());
}
