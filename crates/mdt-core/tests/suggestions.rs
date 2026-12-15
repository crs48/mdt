use mdt_core::Store;

#[test]
fn suggestions_respect_publication_and_visibility() -> anyhow::Result<()> {
    let a = tempfile::tempdir()?;
    let b = tempfile::tempdir()?;
    let writer = Store::open(a.path())?;
    let reader = Store::open(b.path())?;
    let public = writer.publish("One".into(), None)?;
    let private = writer.publish("Second".into(), None)?;
    let hint = "<!-- mdt.audience {\"id\":\"0123456789012345\"} -->\n\nHi";
    let circle = writer.publish(hint.into(), None)?;
    let reply = writer.publish("Yes".into(), Some(circle.id.clone()))?;
    let ids = [
        public.id.clone(),
        private.id.clone(),
        circle.id.clone(),
        reply.id.clone(),
    ];
    reader.import_document(&private.to_markdown()?)?;
    reader.receive_public(&public)?;
    reader.receive_public(&reply)?;
    assert_eq!(reader.suggestion_posts(&ids)?, vec![public.clone()]);
    reader.receive_public(&circle)?;
    assert_eq!(reader.suggestion_posts(&ids)?, vec![public.clone()]);
    let (withdrawal, _) = writer.withdraw(&public.id, String::new())?;
    reader.receive_public(&withdrawal)?;
    assert!(reader.suggestion_posts(&ids)?.is_empty());
    let oversized = vec![public.id; 101];
    assert!(reader.suggestion_posts(&oversized).is_err());
    Ok(())
}
