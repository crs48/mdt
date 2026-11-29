# Performance and scale

MDT now avoids transitive whole-library replication, seeks per-author public pages, bounds serving work according to local policy, and uses indexed tracker accounting. **It is not validated for millions or billions of live peers.** The current single-tracker service and local storage limits remain. The [topology exploration](explorations/0002_[_]_SCALING_MDT_TO_BILLIONS_OF_PEERS.md) defines the distributed discovery, custody and mobile work required to get there.

## Measured local results

One comparison on Apple M1 Max, macOS 26.7, Rust 1.97.1, release builds. Disposable profiles; no public load. Some concurrent build/test activity makes these descriptive measurements, not formal regression thresholds. [Raw results and methodology](benchmarks/2026-11-26/README.md).

| Operation | Before | After | Scope |
| --- | ---: | ---: | --- |
| Tracker inventory refresh p50 | 30.620 ms | 0.278 ms | 10,000 signed peers, 320,000 provider rows; 1,000 refresh samples |
| Tracker inventory refresh p95 | 51.370 ms | 0.300 ms | Same registry-only fixture |
| Provider lookup p50 | 0.043 ms | 0.014 ms | One provider for each queried post |
| Last 100 new-peer announcements p50 | 32.432 ms | 0.497 ms | Near the existing 10,000-peer capacity |
| 100 unchanged sync-page ingests | 4,399 ms | 4.080 ms | No network; existing cursor; now avoids journal writes |
| 1,000 individually durable publishes | 49.637 s | 45.779 s | Small Markdown posts, no media; no strong speedup claim |
| Rebuild 1,000-post index | 658 ms | 638 ms | Signed files and private journal |
| 100 indexed first-page searches | 7 ms | 7 ms | Warm local data |

The refresh median is approximately 110× lower in this fixture. Counters remove repeated whole-table counting, and expiry cleanup now uses an index and bounded batches. Duplicate announcements remain legal at capacity. This does **not** raise the HTTP server's protective global 120-write/minute limit. That limit supports at most 120 once-per-minute heartbeat clients before other writes consume capacity.

The idle improvement comes from removing unnecessary durable work: unchanged cursors no longer append private journal records. Transaction-local installation also avoids verifying/installing the same post twice for its post-row and public-log changes. Reopen avoids replacing an unchanged journal head. File/journal durability is preserved; no `fsync` or SQLite FULL guarantee was disabled for normal writes.

New measurements:

- Batched durable ingestion: 1,000 small posts in 32-post transactions took **19.717 s**. File flushes remain necessary; grouping cursor/journal/index commits reduces overhead.
- Reopening the 1,000-post profile took **1 ms** in this warm run.
- Real loopback swarm: **33 endpoints**, 32 readers × 64 requested posts = **2,048 durable copies**, **31.012 s** total, **66.0 durable copies/s** aggregate, per-reader p50 **3.892 s**, p95 **4.120 s**. Four concurrent downloads; unrelated authors excluded; retry added zero posts. Disk contention on one host dominates parts of this workload.

## Reproduce

```sh
cargo run --release -p mdt-tracker --example registry_benchmark -- 10000
cargo run --release -p mdt-core --example library_benchmark -- 1000
cargo run --release -p mdt-core --example idle_sync_benchmark
cargo run --release -p mdt-net --example swarm_benchmark -- 32 64
python3 scripts/model-network-scale.py
python3 scripts/model-network-scale.py --copies 6 --media-mib 10 --retention-days 365
python3 scripts/check-network-model.py
```

`registry_benchmark` measures signed synthetic records, not live peers. `swarm_benchmark` uses actual endpoints with loopback-only Iroh and disabled relays. The capacity model covers 1M/10M/100M/1B **accounts** algebraically and samples a separate 10,000-custodian placement population. Its future directory throughput, online fractions, storage and traffic assumptions are all included in JSON output. No result should be relabeled as a billion-node load test.

## Topology model findings

The default three-copy sample covers 100,000 objects, 20 equal failure domains and 90% independent peer availability. After one domain fails, **5.076%** of same-domain placements are unavailable versus **0.257%** of diverse placements. Three copies are therefore not a universal high-availability promise. The six-copy scenario had zero diverse-placement failures in that finite sample; that is not zero risk.

For 200,000 Zipf-distributed reads, adding 64 already-populated caches to each of the 100 hottest objects reduced the peak modeled provider from **41,487** to **881** requests. At a hypothetical 500-request/provider capacity per sample window, excess assigned requests fell from **94,462** to **15,364**. The number of providers above that threshold rose from 44 to 54 and p99 load rose: replication spreads work and does not eliminate total cost. These are allocation results; routing, bandwidth, queueing, cache warmup, repair and attacker behavior are absent from the model.

## Runtime resource policy

See [CLI seeding controls](CLI.md#selective-replication-and-seeding). Desktop auto mode only grants larger serving budgets with detected external power and a declared unmetered network. Battery/unknown conditions use small transfer and connection budgets. Shared byte/request buckets prevent reconnects from acquiring fresh allowances within a running node. Lower power limits affect new admissions and ongoing media transfers; dedicated seeders can explicitly opt into full mode.

Mobile serving now requires current native observations of external power, unmetered Wi-Fi, foreground activity, and power saver being off. See [mobile policy and validation](MOBILE.md).

Client-side [peer selection](PEER_SELECTION.md) now combines latency and contribution hints, hedged requests, and two concurrent media downloads. A deterministic allocation model demonstrates near-one ratios among equivalent sources while preserving a large latency advantage; it is not an internet throughput benchmark.

The [2026-11-28 population baseline](benchmarks/network-lab-2026-11-28/README.md) successfully ran **1,001 real loopback endpoints** in one process on the same 64 GiB Mac: 1,000 readers × eight small posts, four concurrent transfers, 8,000 durable copies in 165.999 seconds of transfer time, and 753.95 MiB peak process RSS. Entire-process wall time was 297.09 seconds. This author-sync fixture has no media, tracker, WAN, churn or multi-provider selection. It establishes a useful local test population, not thousand-way concurrent throughput. The [network lab exploration](explorations/0004_[_]_NETWORK_SIMULATION_AND_REAL_PEER_TESTING.md) recommends a Linux virtual network, independent activity ramps, physical soak hosts and small bounded cloud trials.

Automatic replica placement, custody repair, media chunking, independent directory federation/DHT, fair remote admission and adaptive hot-content caches remain unimplemented. A bounded seeder is not yet an archival service.

## Historical baseline

Before portable file storage, the older SQLite-only prototype measured 0.194 ms p50 durable publish, 0.031 ms signing and 0.055 ms verification for approximately 1 KiB bodies on this host. Those publish numbers are **not comparable to the current file+journal durability path** and should not be used as current throughput claims. `cargo run --release -p mdt-core --example benchmark` remeasures signing, verification, current durable publish and first-page feed latency.

## Next evidence required

- Multi-host tests with real NAT/relay fallback, tail latency, churn, hot authors, queue rejection and retries.
- Million-record routing/inventory fixtures with partition migration, expiry, withdrawal, operator loss and adversarial keys.
- Physical phones: charging/battery, suspend/resume, thermal pressure, metered transitions, CPU/RSS and battery drain.
- Mixed media and large-library scans, chunk resumption, retention/repair and measured storage/relay costs.
- Fault injection around journal/SQLite/file commits and hardware power-loss testing before stronger durability claims.
