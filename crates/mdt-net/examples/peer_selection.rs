//! Allocation model only: no transport, churn, cache, or adversarial identities.
use mdt_net::selection::{Traffic, score};
use rand::{Rng, SeedableRng};
use std::{hint::black_box, time::Instant};

fn main() {
    for (name, latencies) in [
        ("equal_latency", [10., 10., 10., 10.]),
        ("large_latency_gap", [2., 80., 80., 80.]),
    ] {
        let mut rng = rand::rngs::StdRng::seed_from_u64(20261128);
        let mut traffic = [Traffic {
            uploaded_bytes: 0,
            downloaded_bytes: 128 * 1024 * 1024,
        }; 4];
        traffic[0].uploaded_bytes = traffic[0].downloaded_bytes;
        let mut assigned = [0usize; 4];
        let requests = 384 * 1024;
        let start = Instant::now();
        for _ in 0..requests {
            let costs: Vec<_> = traffic
                .iter()
                .enumerate()
                .map(|(i, item)| {
                    score(latencies[i], Some(item.ratio_milli()), false) * rng.gen_range(0.9..1.1)
                })
                .collect();
            let selected = (0..4)
                .min_by(|&a, &b| costs[a].total_cmp(&costs[b]))
                .unwrap();
            assigned[selected] += 1;
            traffic[selected].uploaded_bytes += black_box(1024);
        }
        println!(
            "{}",
            serde_json::json!({
                "scenario": name, "requests": requests, "latency_ms": latencies,
                "assignments": assigned,
                "ending_ratios": traffic.map(|item| item.uploaded_bytes as f64 / item.downloaded_bytes as f64),
                "microseconds_per_selection": start.elapsed().as_secs_f64() * 1_000_000. / requests as f64,
                "scope": "deterministic allocation model, not measured network throughput"
            })
        );
    }
}
