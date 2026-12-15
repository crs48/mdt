use mdt_api::website::export;
use mdt_core::{
    Reaction, Store,
    website::{Hosting, Recommendation, Settings},
};
use std::fs;

#[test]
fn snapshot_includes_only_the_authors_public_standalone_heads() -> anyhow::Result<()> {
    let root = tempfile::tempdir()?;
    let alice = Store::open(&root.path().join("alice"))?;
    let bob = Store::open(&root.path().join("bob"))?;
    let other = bob.publish("Another author".into(), None)?;
    alice.receive_public(&other)?;
    let original = alice.publish("Original draft".into(), None)?;
    let revised = alice.revise(vec![original.id], "New version".into(), vec![], None)?;
    alice.publish("A reply".into(), Some(other.id.clone()))?;
    alice.set_reaction(&other.id, Reaction::Like, true)?;
    alice.set_reaction(&other.id, Reaction::Bookmark, true)?;
    let circle = alice.save_circle(None, "friends")?;
    let audience = alice.owned_audience(&circle.id)?;
    let addressed = alice.publish(audience.attach("Circle post")?, None)?;
    alice.revise(vec![addressed.id], "Circle edit".into(), vec![], None)?;
    let removed = alice.publish("Removed".into(), None)?;
    alice.withdraw(&removed.id, "No longer current".into())?;
    let imported =
        mdt_core::Document::create(alice.identity(), "Alice", "Local import".into(), None, None)?;
    alice.import_document(&imported.to_markdown()?)?;
    assert_eq!(alice.site_posts()?, vec![revised.clone()]);
    let out = root.path().join("site");
    let mut settings = Settings::default();
    assert_eq!(export(&alice, &settings, &out)?, 1);
    let profile = out.join("site-data/profile.json");
    assert!(!fs::read_to_string(&profile)?.contains(&circle.id));
    assert!(out.join(".github/workflows/pages.yml").is_file());
    assert!(export(&bob, &settings, &out).is_err());
    fs::write(out.join("style.css"), "custom CSS")?;
    settings.hosting = Hosting::Live;
    export(&alice, &settings, &out)?;
    assert_eq!(fs::read_to_string(out.join("site-data/posts.json"))?, "[]");
    assert_eq!(fs::read_to_string(out.join("style.css"))?, "custom CSS");
    assert!(export(&alice, &settings, alice.root()).is_err());
    Ok(())
}

#[test]
fn invalid_or_missing_data_preserves_the_previous_export() -> anyhow::Result<()> {
    let root = tempfile::tempdir()?;
    let store = Store::open(&root.path().join("author"))?;
    let out = root.path().join("site");
    let unrelated = root.path().join("photos");
    fs::create_dir(&unrelated)?;
    fs::write(unrelated.join("photo.jpg"), b"sample")?;
    assert!(export(&store, &Settings::default(), &unrelated).is_err());
    assert_eq!(fs::read_dir(&unrelated)?.count(), 1);
    let mut settings = store.site_settings()?;
    settings.recommendations.push(Recommendation {
        name: "Jo".into(),
        url: "https://jo.example".into(),
        note: "Wonderful notes".into(),
        ..Default::default()
    });
    store.save_site_settings(&settings)?;
    assert_eq!(store.site_settings()?.recommendations[0].name, "Jo");
    export(&store, &settings, &out)?;
    let profile = out.join("site-data/profile.json");
    let before = fs::read(&profile)?;
    let file = root.path().join("photo.png");
    fs::write(&file, b"sample")?;
    let attachment = store.blobs().import(&file)?;
    let post = store.publish_with_attachments("A photo".into(), None, vec![attachment.clone()])?;
    let original = store.blobs().path(&attachment.hash)?;
    fs::write(&original, b"broken")?;
    assert!(export(&store, &settings, &out).is_err());
    assert_eq!(before, fs::read(&profile)?);
    fs::write(&original, b"sample")?;
    export(&store, &settings, &out)?;
    let public = out.join("site-data").join(attachment.hash);
    assert_eq!(fs::read(&public)?, b"sample");
    store.withdraw(&post.id, String::new())?;
    export(&store, &settings, &out)?;
    assert!(!public.exists());
    settings.recommendations[0].url = "javascript:alert(1)".into();
    assert!(export(&store, &settings, &out).is_err());
    settings.recommendations[0].url = "https://jo.example".into();
    settings
        .recommendations
        .push(settings.recommendations[0].clone());
    assert!(store.save_site_settings(&settings).is_err());
    assert_eq!(store.site_settings()?.recommendations.len(), 1);
    Ok(())
}
