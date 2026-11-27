//! Reproducible local disk/index benchmark. Never uses an existing profile or network.
use anyhow::{Result, ensure};
use mdt_core::{
    Store,
    catalog::{Catalog, Query},
};
use std::time::Instant;

fn main() -> Result<()> {
    let count: usize = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "1000".into())
        .parse()?;
    ensure!((1..=100_000).contains(&count), "Choose 1–100000 posts");
    let root = tempfile::tempdir()?;
    let store = Store::open(root.path())?;
    let start = Instant::now();
    for i in 0..count {
        store.publish(
            format!("Portable post {i}.\n\nText, **Markdown**, and a durable signed file.\n"),
            None,
        )?;
    }
    let publish_ms = start.elapsed().as_millis();
    let start = Instant::now();
    let report = store.rebuild_index()?;
    let rebuild_ms = start.elapsed().as_millis();
    ensure!(
        report.indexed == count && report.public == count && report.invalid.is_empty(),
        "Rebuild mismatch"
    );
    let catalog = Catalog::open(root.path())?;
    let start = Instant::now();
    for _ in 0..100 {
        catalog.search(
            Query {
                text: "Markdown".into(),
                ..Default::default()
            },
            false,
        )?;
    }
    let query_100_ms = start.elapsed().as_millis();
    let replica_root = tempfile::tempdir()?;
    let replica = Store::open(replica_root.path())?;
    let start = Instant::now();
    let mut cursor = 0;
    let mut ingested = 0;
    loop {
        let page = store.public_author_page(&store.identity().public_key(), cursor)?;
        ingested += replica.ingest_page("benchmark-author", cursor, &page)?;
        cursor = page.next;
        if !page.more {
            break;
        }
    }
    ensure!(ingested == count, "Batched ingest mismatch");
    let batch_ingest_ms = start.elapsed().as_millis();
    drop(catalog);
    drop(store);
    let start = Instant::now();
    let _reopened = Store::open(root.path())?;
    let reopen_ms = start.elapsed().as_millis();
    println!(
        "{}",
        serde_json::json!({"posts":count,"publish_ms":publish_ms,"rebuild_ms":rebuild_ms,"query_100_ms":query_100_ms,
            "batch_ingest_ms":batch_ingest_ms,"batch_size":32,"reopen_ms":reopen_ms,"body_bytes_approx":80,"media":false})
    );
    Ok(())
}
