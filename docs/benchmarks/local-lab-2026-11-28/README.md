# Local lab validation — 2026-11-28 Pacific

This validates the local workflow, not an internet-scale capacity claim. Runs used an Apple M1 Max (10 cores, 64 GiB), Rust 1.97.1 and the symbolized optimized `lab` build. The host was busy; recorded load averages were unusually high. Treat timing ranges as provisional observations and repeat on a quiet machine before attributing a performance change to code.

[Recorded aggregates](results.json) include scenario parameters, source fingerprints, binary/image identity, environment, timings, memory and warning decisions. Raw artifacts remain locally under `output/lab/RUN_ID/`; `output/lab/HISTORY.md` and `history.csv` are regenerated after each run.

| Validation | Observed outcome |
| --- | --- |
| Native daily workflow | Regression checks, three normal quick runs, one sampled quick run passed |
| Repeated sampling | Three additional quick profiles passed; compressed captures and symbol sidecars retained |
| 128 readers + four providers | 256/256 signed post/media copies verified; recovery checks passed; 151.3 MiB peak RSS |
| Five rounds on the same peers | 80/80 copies verified; restart/rebuild/withdrawal checks passed |
| Linux impaired IPv4 topology | 16/16 copies verified; provider link down/up and recovery passed; 41.3 MiB peak RSS |
| Original 1,024-copy overload burst | 458 verified, 566 failed; nonzero exit and warning retained |
| Runner controls | Lock exclusion, stale artifact rejection, timeout cleanup, robust deviation filtering, memory units tested |

## Findings

The lab found a production seeding bug: explicitly pausing seeding discarded remaining request/byte credit, so resumed providers could fail immediately. `fa87282` preserves remaining credit across a pause without accruing credit while off or allowing toggles to refill exhausted budgets. A regression test covers both preservation and anti-refill behavior.

The original 128-reader × eight-post burst attempted at least 4,096 availability probes, plus document/media requests, across four providers in a roughly 21.7-second transfer interval. Each provider starts with 600 request tokens and replenishes ten per second. The offered work exceeds those budgets. Observed failures were 534 closed-connection errors, 31 incomplete-media verification failures, and one EOF; without explicit rejection telemetry, individual failures cannot all be conclusively attributed to the limiter. The fixture is retained as `tests/network/overload.toml`. The routine stress scenario uses two posts per reader and passed. Request/byte limits and correctness checks were not relaxed.

The Linux lab initially hit a read-only sysctl mount and then a SIGBUS while using Docker’s Mac-shared filesystem. The successful run uses a non-root container with its own namespaces, no external network, native Linux filesystem storage, and exported artifacts. The IPv4-only topology also avoids an unrelated IPv6 route-restoration error encountered with the dual-stack preset. These are documented harness/environment constraints, not claimed MDT performance improvements.

The first saved sampling capture (`20261129T013430Z-2459f164`) has 2,304 thread samples with resolved names in the symbol sidecar. Many leaf samples are waits (`__psynch_cvwait`, `__fcntl`, `kevent`); MDT stacks frequently include journal commit and atomic file/directory synchronization. These are sampled thread stacks, not CPU percentages. Any future write-path optimization must preserve the existing durability contract and gain crash/recovery coverage before claiming improvement.

The warning mechanism flagged both a slower recovery pass and later setup/transfer outliers. Identical-code runs varied substantially, demonstrating why warnings require investigation rather than automatic regression verdicts. Profiled and unprofiled measurements remain separate cohorts.

## Next experiments

- [ ] Add explicit admission/rejection telemetry and structured backoff behavior under overload.
- [ ] Calibrate RTT, loss and throughput independently of MDT transfer timings.
- [ ] Add private relay/NAT and IPv6 scenarios.
- [ ] Add process-per-peer crash injection and recovery from interrupted writes.
- [ ] Establish quiet-host repeated performance comparisons before changing the durable write path.
- [ ] Run a supervised 24-hour soak with resource-growth sampling before longer endurance runs.
