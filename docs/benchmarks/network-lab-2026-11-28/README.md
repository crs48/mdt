# Real loopback population baseline — 2026-11-28

These are actual MDT/Iroh endpoints with distinct identities and durable profiles, in one process on one Mac. They are not a virtual WAN, standalone daemons, a full-mesh test, or a measurement of simultaneous activity from every peer.

Environment: Apple M1 Max, 10 CPU cores, 64 GiB RAM, macOS 26.7, Rust 1.97.1, native ARM64 release build, local APFS. The machine was in ordinary interactive use; results are descriptive single trials, not statistically established regression thresholds. Source baseline: `26ae5d2`, with only the benchmark reader-count guard extended for the 1,000-reader trial. Docker was not involved in these measurements. [`environment.json`](environment.json) records the environment and extended-benchmark source/binary hashes.

Clippy ran during part of the 1,000-reader trial. Repeat measurements on an otherwise idle host before interpreting small timing differences or setting throughput thresholds.

| Readers + seeder | Post copies | Transfer seconds | Process wall seconds | Peak process RSS | Per-reader sync p50/p95 |
| --- | ---: | ---: | ---: | ---: | --- |
| 32 + 1 | 256 | 5.262 | 11.45 | 46.11 MiB | 637 / 722 ms |
| 128 + 1 | 1,024 | 21.243 | 40.84 | 116.14 MiB | 666 / 775 ms |
| 1,000 + 1 | 8,000 | 165.999 | 297.09 | 753.95 MiB | 641 / 787 ms |

The seed has eight own posts and eight unrelated posts, each about 1 KiB before metadata. Each reader receives exactly the eight requested-author posts; unrelated posts are excluded. A final repeat sync receives zero new posts. There is no media, tracker, public relay, NAT, loss, churn, or peer-selection comparison. The harness calls author sync, not multi-provider `fetch_from`.

Four readers transfer concurrently. The other endpoints stay instantiated. The transfer interval includes queued batches but excludes fixture construction, endpoint startup and shutdown. Per-reader sync duration starts after the semaphore permit, so it excludes time waiting in the workload queue. `/usr/bin/time` includes the entire process lifecycle; its CPU and RSS fields cover the benchmark process rather than the whole system. macOS reports maximum RSS in bytes. Kernel memory, file cache and VM overhead are not part of that RSS figure.

Reproduce from the repository root:

```sh
cargo build --locked --release -p mdt-net --example swarm_benchmark
/usr/bin/time -l target/release/examples/swarm_benchmark 32 8
/usr/bin/time -l target/release/examples/swarm_benchmark 128 8
/usr/bin/time -l target/release/examples/swarm_benchmark 1000 8
```

The binary uses temporary profiles and removes them at exit. The source enforces at most 1,024 readers, 256 posts per author and 32,768 total copies. Defaults remain 32 readers × 64 posts. The independent `.json` and `.time.txt` outputs in this directory retain synthetic aggregate metrics only.

All three runs passed their scope/count/duplicate checks. The similar rates, around 48–49 durable copies/s, primarily characterize this fixed-concurrency, shared-disk workload. They do not establish maximum transport bandwidth or internet performance. The extended harness also passed Clippy with warnings denied; oversized/empty populations and workloads above the preserved copy limit were checked to fail before fixture creation.

See the [research and proposed lab](../../explorations/0004_[_]_NETWORK_SIMULATION_AND_REAL_PEER_TESTING.md) for the experiments needed next.
