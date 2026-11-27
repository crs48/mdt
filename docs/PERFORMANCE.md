# Performance baseline

Run `cargo run --release -p mdt-core --example benchmark`. It creates a temporary
profile and processes 1,000 approximately 1 KiB posts. Publication includes
signing and a SQLite WAL transaction with `synchronous=FULL`. Feed timings load
and deserialize the first 50 records from the resulting 1,000-post history.

One local run on 2026-11-26: Apple M1 Max, macOS 26.7, Rust 1.97.1, release build.
The machine was also compiling the native client, so these are initial descriptive
measurements, not controlled comparison results or regression thresholds.

| Operation | p50 (ms) | p95 (ms) | p99 (ms) |
| --- | ---: | ---: | ---: |
| Canonicalize, hash, sign | 0.031 | 0.042 | 0.096 |
| Verify | 0.055 | 0.063 | 0.162 |
| Durable local publish | 0.194 | 0.429 | 1.886 |
| Read 50-post feed | 0.083 | 0.132 | 0.276 |

These numbers exclude the UI bridge, rendering, network transfer, actual hardware
power-loss testing, memory use, and energy use. They are **not mobile performance
claims**. Next measurements should use fixed datasets and physical phones, including
large mixed-media posts, long histories, Mermaid/math, relay fallback, suspend/resume,
network transitions, keyboard latency, RSS, and battery use.

The prototype defers Markdown and Mermaid modules, uses keyset feed pagination,
streams files with bounded buffers, limits per-peer work, and runs store operations
off the UI thread. There is no GPUI-vs-Tauri benchmark yet.
