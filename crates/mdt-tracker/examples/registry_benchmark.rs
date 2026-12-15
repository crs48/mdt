//! Isolated SQLite registry benchmark: signed synthetic records, no network traffic.
use anyhow::{Result, ensure};
use mdt_core::Identity;
use mdt_net::{PeerInfo, encode_ticket};
use mdt_tracker::{protocol::Announcement, registry::Registry};
use serde_json::json;
use std::time::Instant;

fn distribution(mut values: Vec<f64>) -> serde_json::Value {
    values.sort_by(f64::total_cmp);
    let at = |q: f64| values[((values.len() - 1) as f64 * q).round() as usize];
    json!({"samples":values.len(),"p50_ms":at(0.5),"p95_ms":at(0.95),"p99_ms":at(0.99)})
}
fn announcement(i: usize, now: u64) -> Result<Announcement> {
    // Deterministic test-only identities, never real accounts or advertised endpoints.
    let mut seed = [0; 32];
    seed[..8].copy_from_slice(&(i as u64).to_le_bytes());
    let identity = Identity::from_seed(seed);
    seed[31] = 1; // A separate deterministic transport key for each benchmark peer.
    let info = PeerInfo {
        address: iroh::EndpointAddr::new(iroh::SecretKey::from_bytes(&seed).public()),
        author: identity.public_key(),
        name: "Synthetic benchmark peer".into(),
        epoch: "0".repeat(32),
    };
    Announcement::create(
        &identity,
        encode_ticket(&identity, info)?,
        (0..32).map(|j| format!("{i:032x}{j:032x}")).collect(),
        now,
    )
}
fn main() -> Result<()> {
    let count = std::env::args()
        .nth(1)
        .unwrap_or("10000".into())
        .parse::<usize>()?;
    ensure!(
        (100..=10000).contains(&count),
        "Use 100..10000 synthetic peers"
    );
    let directory = tempfile::tempdir()?;
    let registry = Registry::open(&directory.path().join("tracker.sqlite"))?;
    let now = mdt_core::now();
    // Fixture generation/signing excluded. Registry verification, locks and fsync included.
    let fixtures = (1..=count)
        .map(|i| announcement(i, now))
        .collect::<Result<Vec<_>>>()?;
    let mut inserts = Vec::with_capacity(count);
    for record in &fixtures {
        let started = Instant::now();
        registry.announce(record, now)?;
        inserts.push(started.elapsed().as_secs_f64() * 1000.);
    }
    let mut refresh = Vec::new();
    let mut lookups = Vec::new();
    for record in fixtures.iter().step_by((count / 1000).max(1)) {
        let started = Instant::now();
        registry.announce(record, now)?;
        refresh.push(started.elapsed().as_secs_f64() * 1000.);
        let started = Instant::now();
        assert_eq!(registry.providers(&record.presence.posts[0], now)?.len(), 1);
        lookups.push(started.elapsed().as_secs_f64() * 1000.);
    }
    println!(
        "{}",
        json!({"peers":count,"providers":count*32,"fixture":"synthetic signed records; no sockets or HTTP; SQLite FULL",
        "insert_first_100":distribution(inserts[..100].to_vec()),"insert_last_100":distribution(inserts[count-100..].to_vec()),
        "insert_all":distribution(inserts),"refresh":distribution(refresh),"lookup":distribution(lookups)})
    );
    Ok(())
}
