use mdt_core::{Store, library};
use std::fs;

#[test]
fn flat_files_recreate_hierarchy_history_and_media_without_any_database_or_names() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("source")).unwrap();
    let file = dir.path().join("photo.png");
    fs::write(&file, b"Shared attachment").unwrap();
    let attachment = store.blobs().import(&file).unwrap();
    let root = store
        .publish_with_attachments("Root".into(), None, vec![attachment.clone()])
        .unwrap();
    let first = store
        .revise(
            vec![root.id.clone()],
            "First".into(),
            vec![attachment.clone()],
            None,
        )
        .unwrap();
    let last = store
        .revise(
            vec![first.id.clone()],
            "Last".into(),
            vec![attachment.clone()],
            None,
        )
        .unwrap();
    let flat = dir.path().join("flat");
    assert_eq!(
        store
            .export_collection(&flat, true, false)
            .unwrap()
            .documents,
        3
    );
    assert!(flat.join("media").join(&attachment.hash).is_file());
    // Neither basenames nor traversal/arrival order carry identity.
    for (i, post) in [&last, &first, &root].iter().enumerate() {
        fs::rename(
            flat.join(format!("{}.mdt", post.id)),
            flat.join(format!(
                "arbitrary-{i}.{}",
                if i == 0 { "bin" } else { "MDT" }
            )),
        )
        .unwrap();
    }
    // No import receipt, database, original key or meaningful filename is needed.
    let raw_profile = dir.path().join("raw-profile");
    fs::create_dir_all(raw_profile.join("library/media")).unwrap();
    for entry in fs::read_dir(&flat).unwrap() {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_file() {
            fs::copy(
                entry.path(),
                raw_profile.join("library").join(entry.file_name()),
            )
            .unwrap();
        }
    }
    fs::copy(
        flat.join("media").join(&attachment.hash),
        raw_profile.join("library/media").join(&attachment.hash),
    )
    .unwrap();
    let raw_store = Store::open(&raw_profile).unwrap();
    assert_eq!(
        raw_store.revision_history(&root.id, None).unwrap().heads,
        vec![last.id.clone()]
    );
    assert!(raw_store.public_page(0).unwrap().posts.is_empty());
    assert!(raw_store.blobs().available(&attachment));
    raw_store.organize_library().unwrap();
    for post in [&root, &first, &last] {
        assert_eq!(
            raw_store.post_path(&post.id).unwrap(),
            raw_profile.join(library::relative_path(post, false))
        );
    }
    let target = Store::open(&dir.path().join("target")).unwrap();
    let report = target.import_collection(&flat).unwrap();
    assert_eq!((report.imported, report.missing_media), (3, 0));
    assert!(report.diagnostics.invalid.is_empty());
    assert_eq!(
        target.revision_history(&root.id, None).unwrap().heads,
        vec![last.id.clone()]
    );
    for post in [&root, &first, &last] {
        assert_eq!(target.get(&post.id).unwrap().unwrap(), *post);
        assert_eq!(
            target.post_path(&post.id).unwrap(),
            target.root().join(library::relative_path(post, false))
        );
        assert!(
            target
                .post_path(&post.id)
                .unwrap()
                .parent()
                .unwrap()
                .join("media")
                .join(&attachment.hash)
                .is_file()
        );
    }
    assert!(target.public_page(0).unwrap().posts.is_empty());
    assert_eq!(target.import_collection(&flat).unwrap().duplicates, 3);
    let public = dir.path().join("public-export");
    assert_eq!(
        target
            .export_collection(&public, true, false)
            .unwrap()
            .documents,
        0
    );
    let organized = dir.path().join("organized");
    assert_eq!(
        target
            .export_collection(&organized, false, true)
            .unwrap()
            .documents,
        3
    );
    let recovered = Store::open(&dir.path().join("recovered")).unwrap();
    assert_eq!(recovered.import_collection(&organized).unwrap().imported, 3);
    assert_eq!(
        recovered.revision_history(&last.id, None).unwrap().heads,
        vec![last.id]
    );
}

#[test]
fn rebuild_accepts_flat_managed_files_and_organization_never_uses_placement_as_permission() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    let post = store
        .publish("Keep public permission".into(), None)
        .unwrap();
    let old_path = store.post_path(&post.id).unwrap();
    let flat = dir.path().join("library/misnamed.MDT");
    fs::rename(&old_path, &flat).unwrap();
    let report = store.rebuild_index().unwrap();
    assert_eq!((report.indexed, report.public), (1, 1));
    assert_eq!(store.post_path(&post.id).unwrap(), flat);
    store.organize_library().unwrap();
    assert_eq!(store.post_path(&post.id).unwrap(), old_path);
    assert!(flat.is_file());
    drop(store);
    fs::remove_file(dir.path().join("mdt.sqlite")).unwrap();
    let recovered = Store::open(dir.path()).unwrap();
    assert_eq!(recovered.get(&post.id).unwrap().unwrap(), post);
    assert_eq!(recovered.public_page(0).unwrap().posts.len(), 1);
}
