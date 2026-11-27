//! Idle synchronization must avoid repeated durable writes when nothing changed.
use mdt_core::{Store, store::SyncPage};
use std::time::Instant;
fn main() -> anyhow::Result<()> {
    let root = tempfile::tempdir()?;
    let store = Store::open(root.path())?;
    let page = SyncPage {
        posts: vec![],
        next: 1,
        more: false,
    };
    store.ingest_page("fixture", 0, &page)?;
    let start = Instant::now();
    for _ in 0..100 {
        assert_eq!(store.ingest_page("fixture", 1, &page)?, 0);
    }
    println!(
        "{}",
        serde_json::json!({"idle_syncs":100,"elapsed_ms":start.elapsed().as_secs_f64()*1000.,"fixture":"empty verified page; existing cursor; isolated durable profile"})
    );
    Ok(())
}
