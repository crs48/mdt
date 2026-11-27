use mdt_core::{Document, Store};
use std::io::Write;

#[test]
fn media_manifest_is_signed_and_corruption_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    let source = dir.path().join("photo.png");
    std::fs::write(&source, b"image bytes").unwrap();
    let attachment = store.blobs().import(&source).unwrap();
    let post = store
        .publish_with_attachments(String::new(), None, vec![attachment.clone()])
        .unwrap();
    assert_eq!(
        Document::from_markdown(&post.to_markdown().unwrap()).unwrap(),
        post
    );
    let mut changed = post.clone();
    changed.metadata.attachments[0].name = "other.png".into();
    assert!(changed.verify().is_err());
    let mut tmp = store.blobs().temporary().unwrap();
    tmp.write_all(b"wrong bytes").unwrap();
    assert!(store.blobs().commit(tmp, &attachment).is_err());
    let mut unsafe_path = attachment.clone();
    unsafe_path.hash = "../../author.key".into();
    assert!(unsafe_path.validate().is_err());
    assert!(store.blobs().path("../../author.key").is_err());
    assert_eq!(
        store.public_attachment(&attachment.hash).unwrap(),
        Some(attachment)
    );
}

#[test]
fn private_draft_attachments_are_not_offered_to_peers() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    let source = dir.path().join("draft.txt");
    std::fs::write(&source, b"not yet public").unwrap();
    let attachment = store.blobs().import(&source).unwrap();
    assert!(store.public_attachment(&attachment.hash).unwrap().is_none());
}
