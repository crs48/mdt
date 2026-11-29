//! Real loopback Iroh endpoints and durable replicas; no relays or public discovery.
use anyhow::{Result, ensure};
use mdt_core::{Document, Identity, Store};
use mdt_net::{
    Node,
    seeding::{Config, Mode, Network},
};
use serde_json::json;
use std::{sync::Arc, time::Instant};

#[tokio::main]
async fn main() -> Result<()> {
    let args = std::env::args().collect::<Vec<_>>();
    let peers = args
        .get(1)
        .map(|n| n.parse())
        .transpose()?
        .unwrap_or(32usize);
    let posts = args
        .get(2)
        .map(|n| n.parse())
        .transpose()?
        .unwrap_or(64usize);
    ensure!(
        (1..=1024).contains(&peers) && (1..=256).contains(&posts) && peers * posts <= 32768,
        "Use 1..1024 readers, 1..256 posts, and at most 32768 total post copies"
    );
    let root = tempfile::tempdir()?;
    let seed = Arc::new(Store::open(root.path().join("seed").as_path())?);
    seed.set_setting(
        "seeding_config",
        &serde_json::to_string(&Config {
            mode: Mode::Full,
            network: Network::Unmetered,
        })?,
    )?;
    let other = Identity::generate();
    for i in 0..posts {
        seed.publish(format!("Post {i}: {}", "Markdown ".repeat(110)), None)?;
        seed.receive_public(&Document::create(
            &other,
            "Other",
            format!("Unrelated {i}"),
            None,
            None,
        )?)?;
    }
    let server = Node::start(seed, true).await?;
    let ticket = server.ticket()?;
    let mut clients = Vec::new();
    for i in 0..peers {
        let store = Arc::new(Store::open(
            root.path().join(format!("reader-{i}")).as_path(),
        )?);
        clients.push(Arc::new(Node::start(store, true).await?));
    }
    let started = Instant::now();
    let parallelism = Arc::new(tokio::sync::Semaphore::new(4));
    let mut jobs = tokio::task::JoinSet::new();
    for node in &clients {
        let node = node.clone();
        let ticket = ticket.clone();
        let permits = parallelism.clone();
        jobs.spawn(async move {
            let _permit = permits.acquire().await?;
            let started = Instant::now();
            let result = node.sync(&ticket).await?;
            ensure!(
                result.received == posts && result.caught_up,
                "Incomplete or unscoped replication"
            );
            Ok::<_, anyhow::Error>(started.elapsed().as_secs_f64() * 1000.)
        });
    }
    let mut durations = Vec::new();
    while let Some(result) = jobs.join_next().await {
        durations.push(result??);
    }
    let elapsed = started.elapsed().as_secs_f64();
    assert_eq!(clients[0].sync(&ticket).await?.received, 0);
    durations.sort_by(f64::total_cmp);
    println!(
        "{}",
        json!({"fixture":"real loopback Iroh; durable Markdown+SQLite; no media; four simultaneous downloads; no public relays",
        "endpoints":peers+1,"readers":peers,"posts_per_author":posts,"unrelated_posts_excluded":posts,
        "elapsed_seconds":elapsed,"durable_posts_per_second":(peers*posts) as f64/elapsed,
        "sync_p50_ms":durations[(peers-1)/2],"sync_p95_ms":durations[((peers-1) as f64*0.95).round() as usize],"duplicate_retry_received":0})
    );
    for node in clients {
        node.close().await;
    }
    server.close().await;
    Ok(())
}
