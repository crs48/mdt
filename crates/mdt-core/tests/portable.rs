use mdt_core::{Store, draft, portable};
use std::{fs, io::Write};

#[test]
fn draft_media_and_bundle_round_trip_preserve_signed_bytes() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    let folder = root.path().join("working");
    fs::create_dir_all(folder.join("media")).unwrap();
    fs::write(folder.join("media/photo.png"), b"some image bytes").unwrap();
    // Large data and custom views remain ordinary hashed media, never parsed as metadata.
    let dataset = format!("[0{}]", ",1".repeat(mdt_core::document::MAX_FILE));
    fs::write(folder.join("media/data.json"), dataset.as_bytes()).unwrap();
    fs::write(
        folder.join("media/view.html"),
        b"<html><body>Read me</body></html>",
    )
    .unwrap();
    let file = folder.join("draft.md");
    fs::write(
        &file,
        "Unicode 世界\n\n![A diagram](media/photo.png)\n\n[Source][s] and [Source again][s] and [Help][help]\n\n[s]: media/data.json\n[help]: https://example.org/docs\n\n[Custom view](media/view.html)\n",
    )
    .unwrap();
    let prepared = draft::prepare(&file, store.blobs(), &store.identity().public_key()).unwrap();
    assert_eq!(prepared.attachments.len(), 3);
    assert!(prepared.body.contains("[Custom view](media/"));
    assert!(prepared.body.len() < 1024);
    assert!(!prepared.body.contains("data.json"));
    assert!(prepared.body.contains("[help]: https://example.org/docs"));
    let data = prepared
        .attachments
        .iter()
        .find(|a| a.name == "data.json")
        .unwrap();
    assert_eq!(data.size as usize, dataset.len());
    assert_eq!(prepared.body.matches(&data.hash).count(), 2);
    assert!(prepared.body.contains("![A diagram](media/"));
    assert!(prepared.body.contains("[Source](media/"));
    let post = store
        .publish_with_attachments(prepared.body, None, prepared.attachments)
        .unwrap();
    let retained = store.post_path(&post.id).unwrap();
    let from_directory = portable::load(retained.parent().unwrap()).unwrap();
    assert_eq!(from_directory.post, post);
    assert!(from_directory.verify_media().unwrap().is_empty());
    let bundle = root.path().join("post.mdt.zip");
    assert!(
        store
            .export(&post.id, &bundle)
            .unwrap()
            .missing_media
            .is_empty()
    );
    let loaded = portable::load(&bundle).unwrap();
    assert_eq!(loaded.post, post);
    assert!(loaded.verify_media().unwrap().is_empty());
    let other = tempfile::tempdir().unwrap();
    let imported = Store::open(other.path()).unwrap();
    let report = imported.ingest(&bundle).unwrap();
    assert_eq!(report.post, post);
    assert!(report.missing_media.is_empty());
    assert!(imported.public_page(0).unwrap().posts.is_empty());
    let exported = root.path().join("standalone/post.mdt");
    imported.export(&post.id, &exported).unwrap();
    assert_eq!(portable::load(&exported).unwrap().post, post);
    assert!(
        portable::load(&exported)
            .unwrap()
            .verify_media()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn missing_media_is_reported_and_corrupt_media_prevents_ingestion() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    fs::write(root.path().join("image.png"), b"original").unwrap();
    let a = store
        .blobs()
        .import(&root.path().join("image.png"))
        .unwrap();
    let post = store
        .publish_with_attachments("Image".into(), None, vec![a.clone()])
        .unwrap();
    let export = root.path().join("export/post.md");
    store.export(&post.id, &export).unwrap();
    let other = tempfile::tempdir().unwrap();
    let imported = Store::open(other.path()).unwrap();
    let media = export.parent().unwrap().join("media").join(&a.hash);
    fs::write(&media, b"tampered").unwrap();
    assert!(imported.ingest(&export).is_err());
    assert!(imported.get(&post.id).unwrap().is_none());
    fs::remove_file(media).unwrap();
    assert_eq!(
        imported.ingest(&export).unwrap().missing_media,
        vec![a.hash]
    );
}

fn zip(path: &std::path::Path, entries: &[(&str, &[u8])]) {
    let mut zip = zip::ZipWriter::new(fs::File::create(path).unwrap());
    for (name, bytes) in entries {
        zip.start_file(
            *name,
            zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored),
        )
        .unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap();
}

#[test]
fn unsafe_and_duplicate_zip_entries_are_rejected_before_extracting() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("unsafe.zip");
    zip(&path, &[("../escaped", b"bad")]);
    assert!(portable::load(&path).is_err());
    assert!(!root.path().parent().unwrap().join("escaped").exists());
    zip(&path, &[("post.md", b"one"), ("post.xx", b"two")]);
    let bytes = fs::read(&path).unwrap();
    let mut duplicated = bytes.clone();
    for i in 0..bytes.len() - 7 {
        if &bytes[i..i + 7] == b"post.xx" {
            duplicated[i..i + 7].copy_from_slice(b"post.md");
        }
    }
    fs::write(&path, duplicated).unwrap();
    assert!(
        portable::load(&path)
            .unwrap_err_string()
            .contains("Duplicate")
    );
}

trait ErrorString {
    fn unwrap_err_string(self) -> String;
}
impl<T> ErrorString for anyhow::Result<T> {
    fn unwrap_err_string(self) -> String {
        match self {
            Ok(_) => panic!("expected rejection"),
            Err(e) => e.to_string(),
        }
    }
}

#[test]
fn drafts_bind_account_and_cannot_read_files_outside_their_media_directory() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    let draft = store.create_draft(None).unwrap();
    assert!(draft::prepare(&draft, store.blobs(), &"f".repeat(64)).is_err());
    let input = root.path().join("plain.md");
    fs::write(&input, "[secret](media/../../author.key)").unwrap();
    assert!(draft::prepare(&input, store.blobs(), &store.identity().public_key()).is_err());
    #[cfg(unix)]
    {
        fs::create_dir_all(root.path().join("media")).unwrap();
        std::os::unix::fs::symlink(
            root.path().join("author.key"),
            root.path().join("media/key"),
        )
        .unwrap();
        fs::write(&input, "[secret](media/key)").unwrap();
        assert!(draft::prepare(&input, store.blobs(), &store.identity().public_key()).is_err());
    }
}

#[test]
fn toml_drafts_keep_the_request_and_reject_ambiguous_or_obsolete_headers() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    let file = store.create_draft(None).unwrap();
    assert!(fs::read_to_string(&file).unwrap().starts_with("+++\n"));
    let media = file.parent().unwrap().join("media");
    fs::create_dir(&media).unwrap();
    fs::write(media.join("notes.txt"), "Keep these bytes").unwrap();
    let raw = fs::read_to_string(&file).unwrap();
    let (front, _) = raw
        .strip_prefix("+++\n")
        .unwrap()
        .split_once("\n+++\n")
        .unwrap();
    let mut header: draft::Header = toml::from_str(front).unwrap();
    header.attachments = vec!["media/notes.txt".into()];
    let body = "Exact draft  \r\n\n+++\n";
    fs::write(
        &file,
        format!(
            "+++\n# editable draft\n{}+++\n{body}",
            toml::to_string_pretty(&header).unwrap()
        ),
    )
    .unwrap();
    let toml = draft::prepare(&file, store.blobs(), &store.identity().public_key()).unwrap();
    fs::write(
        &file,
        format!(
            "---\n{}\n---\n{body}",
            serde_json::to_string_pretty(&header).unwrap()
        ),
    )
    .unwrap();
    assert_eq!(toml.request_id, header.request_id);
    assert_eq!(toml.attachments.len(), 1);
    assert!(toml.body.starts_with(body));
    assert!(draft::prepare(&file, store.blobs(), &store.identity().public_key()).is_err());
    for invalid in [
        raw.replace("mdt.draft.v3", "mdt.draft.v2"),
        raw.replace('\n', "\r\n"),
        format!("\u{feff}{raw}"),
        format!(" {raw}"),
    ] {
        fs::write(&file, invalid).unwrap();
        assert!(draft::prepare(&file, store.blobs(), &store.identity().public_key()).is_err());
    }
    fs::write(
        &file,
        format!(
            "+++\n{}+++\n{body}",
            toml::to_string(&header)
                .unwrap()
                .replace("format =", "format = \"mdt.draft.v1\"\nformat =")
        ),
    )
    .unwrap();
    assert!(draft::prepare(&file, store.blobs(), &store.identity().public_key()).is_err());
    let signed = store.publish("Signed post".into(), None).unwrap();
    fs::write(&file, signed.to_markdown().unwrap()).unwrap();
    assert!(draft::prepare(&file, store.blobs(), &store.identity().public_key()).is_err());
}

#[test]
fn committed_example_verifies_as_markdown_and_bundle() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let document = portable::load(&root.join("portable-post/post.md")).unwrap();
    let bundle = portable::load(&root.join("portable-post.mdt.zip")).unwrap();
    assert_eq!(document.post, bundle.post);
    assert!(document.verify_media().unwrap().is_empty());
    assert!(bundle.verify_media().unwrap().is_empty());
}

#[test]
fn bundle_symlinks_and_oversized_members_are_rejected() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("bad.zip");
    let mut writer = zip::ZipWriter::new(fs::File::create(&path).unwrap());
    writer
        .add_symlink(
            "post.md",
            "/etc/passwd",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
    writer.finish().unwrap();
    assert!(portable::load(&path).is_err());
    zip(&path, &[("post.md", b"tiny")]);
    let mut bytes = fs::read(&path).unwrap();
    let central = bytes.windows(4).position(|s| s == b"PK\x01\x02").unwrap();
    bytes[central + 24..central + 28]
        .copy_from_slice(&(mdt_core::document::MAX_FILE as u32 + 1).to_le_bytes());
    fs::write(&path, bytes).unwrap();
    assert!(portable::load(&path).is_err());
}

#[test]
fn article_bundle_preserves_all_thirty_two_attachments() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    let attachments = (0..32)
        .map(|i| {
            let path = root.path().join(format!("image-{i}.png"));
            fs::write(&path, [i; 16]).unwrap();
            store.blobs().import(&path).unwrap()
        })
        .collect();
    let article = store
        .publish_with_attachments("# Gallery\n\nA portable article".into(), None, attachments)
        .unwrap();
    let bundle = root.path().join("article.zip");
    store.export(&article.id, &bundle).unwrap();
    let decoded = portable::load(&bundle).unwrap();
    assert_eq!(decoded.post, article);
    assert!(decoded.verify_media().unwrap().is_empty());
}
