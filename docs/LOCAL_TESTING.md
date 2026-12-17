# Local network testing and profiling

The local lab runs real MDT code with synthetic identities and disposable data. It exercises multi-provider fetch, signed files, media hashes, provider interruption/recovery, a stopped/reopened reader, transfer-counter persistence, rebuilding after removal of SQLite, and withdrawal visibility after reconstruction. Production durability and serving budgets remain enabled.

## Three native desktop peers

From the repository root, use Node 24, pnpm, the Tauri development prerequisites and a graphical desktop session. The runner has been exercised on macOS.

```sh
pnpm build
node tests/desktop/peers.mjs
```

The runner builds the debug app and a local tracker, serves the built renderer on `127.0.0.1:18746`, and opens three native windows. Each process gets a temporary profile with a separate signing key and loopback transport. Leave the windows alone while the test runs. It drives controls in the WebViews, uses native commands for fixtures and assertions, and advances animations in background windows so dialogs can close. The app's actual discovery timer runs normally. Allow about two minutes after compilation.

```mermaid
sequenceDiagram
    participant A as Ada
    participant B as Ben
    participant C as Cam
    A->>B: Signed posts and attachment
    B->>B: Follow Ada and save a private bookmark
    B->>A: Public reply and like
    B->>C: Ben's own signed events
    A->>C: Parent post and attachment
    B->>A: Withdraw like
    B->>B: Restart with the same profile
    A-->>B: Next scheduled sync updates Following
    B->>B: Unfollow and check local history
```

The runner checks invalid and self tickets, repeat sync, exact file contents, activity counts and the open Following feed. It stops its own processes and removes their temporary profiles on completion. It requires no social accounts or public relay.

On macOS the runner disables App Nap for these test processes only. The test verifies delivery between awake apps. A sleeping Mac or a throttled background process can miss the scheduled interval.

## Local Clips calls

With Playwright Core, its Chromium browser, FFmpeg and ffprobe available, run both guest modes from the repository root.

```sh
MDT_LOOPBACK_RTC=1 node tests/desktop/clips.cjs
MDT_LOOPBACK_RTC=1 MDT_NATIVE_GUEST=1 node tests/desktop/clips.cjs
```

These checks use real browser WebRTC with synthetic media, simulated IPC and a mock relay. The runner disables public ICE servers and routes candidate addresses through loopback. They cover recording, review, MP4 export and hangup. They leave connectivity through routers and public relays untested.

## Working checklist

- [x] Add bounded scenarios using the production fetch path.
- [x] Add a symbolized optimized build and versioned per-request artifacts.
- [x] Verify native transfers and recovery against signed source files.
- [x] Fix serving-credit loss discovered when toggling seeding off/on.
- [x] Verify the isolated Linux network with delay/loss and link interruption.
- [x] Capture and inspect a real sampling profile.
- [x] Establish repeated comparable baselines and exercise anomaly warnings.
- [x] Validate heavier load and a short multi-round soak.
- [x] Start source-change monitoring and schedule retained daily profiles at 04:00 America/Los_Angeles.

## Commands

From the repository root, with Python 3.11+, Cargo and the normal workspace toolchain:

```sh
python3 scripts/lab.py check
python3 scripts/lab.py quick --repeat 3
python3 scripts/lab.py quick --profile
python3 scripts/lab.py stress
python3 scripts/lab.py soak
python3 scripts/lab.py netem
python3 scripts/lab.py daily
python3 scripts/lab.py watch-start
python3 scripts/lab.py watch-status
python3 scripts/lab.py watch-stop
python3 scripts/lab.py compare BASELINE_BATCH.json CANDIDATE_BATCH.json
```

`check` runs the Python runner checks, lab unit tests, the network library/replication/selection tests, and the agent API's real peer-selection regression, then the quick scenario. The broader repository suites remain in normal CI. `watch-start` launches a local background watcher, `watch-status` reports its process and log, and `watch-stop` stops it and its active child. It waits for ten seconds of stable source/configuration hashes, then runs tests and a sampled quick pass. Only one lab run may execute at a time; the watcher waits while a daily/manual run holds the lock. It survives closing the terminal, but must be restarted after a reboot. `watch --profile` is the foreground equivalent. `--no-build` requires a matching build fingerprint. Use `--scenario PATH.toml` for a custom bounded scenario, and `--keep-profiles` to retain the synthetic on-disk peer profiles after successful runs.

| Scenario | Readers / providers | Workload | Time ceiling |
| --- | --- | --- | --- |
| quick | 8 / 2 | Four posts and 16 KiB media each; two active reader batches; recovery checks | 180 s |
| stress | 128 / 4 | Two posts and 64 KiB media each; eight active reader batches; recovery checks | 900 s |
| soak | 8 / 2 | 120 rounds on the same live peers; two new posts per round; 10 s between rounds | 3,600 s |
| netem | 4 / 2 | Real Linux namespaces; 20 ms per configured link direction, 1% loss, 2,048 kbit/s shaping; link down/up | 240 s |

`quick --scenario tests/network/overload.toml` preserves the original 128-reader × eight-post burst. It intentionally offers more work than the default provider request buckets can sustain; failures are reported and retained, not counted as success. Use it to investigate saturation/backoff, not as a daily pass/fail gate.

The workload is explicitly a bounded, closed-loop batch workload. Queue wait is recorded separately from fetch and verification latency. It is not an open-loop offered-load generator or a test of all peers transmitting simultaneously. Scenario limits cap reader count, total copies, media per profile and elapsed time. The runner also stops a run exceeding its disk budget (2 GiB by default) and terminates its own child process group on timeout/cancellation.

## Isolation

Native tests use loopback only. The optional `mdt-net/lab` feature exposes an explicit-interface transport using Iroh's minimal configuration with public discovery and relays disabled; normal application defaults are unchanged.

The `netem` command builds `deploy/lab/Dockerfile` and runs a dedicated, named container with **no external network**, 4 CPUs, 4 GiB memory and a PID ceiling. It mounts only its read-only scenario. Peer data lives on the container’s native Linux filesystem, and results are copied out before removing the container. Network administration, a relaxed seccomp profile and unmasked system paths are scoped to this non-root, disposable container so Patchbay can create user/network namespaces. It does not mount the Docker socket, use host networking, or change host firewall/sysctl settings. Other local containers are not stopped or altered. The initial image build needs internet access for dependencies; the actual experiment does not.

```mermaid
flowchart LR
  Scenario[TOML scenario] --> Runner[Bounded runner and exclusive lock]
  Runner --> Native[Loopback MDT endpoints]
  Runner --> Container[Isolated Linux container]
  Container --> Namespaces[Real MDT endpoints behind shaped links]
  Native --> Evidence[Events, signed-data checks, timings and resource metrics]
  Namespaces --> Evidence
  Evidence --> History[Compatible history and deviation warnings]
  Profiler[Sampling profiler] --> History
```

The first virtual topology uses an IPv4-only shared router and distinct device namespaces. It tests real QUIC over impaired links, not IPv6 behavior, internet NAT traversal or relay failover. Those remain explicit next additions. Likewise, orderly node shutdown/restart and cache deletion are not physical power-loss or SIGKILL durability tests.

## Profiles and history

`--profile` uses Samply at 99 Hz against the optimized `lab` Cargo profile (symbols retained, LTO disabled, 16 codegen units). Compare like builds; these timings are not interchangeable with shipping release numbers. The current Mac has Samply 0.13.1 installed under `.local/tools/` from its official release with checksum verification. On another host, install Samply and pass `--profiler /path/to/samply`.

Open a saved capture with `samply load output/lab/RUN/profile.json.gz` (use the installed executable’s full path if it is not on `PATH`). Keep `profile.json.syms.json` beside the capture.

Profiles are saved with symbol sidecars so an older run remains inspectable after rebuilding the binary. They are never automatically uploaded. The profile itself, scenario, source fingerprint, Git revision, binary hash, toolchain, environment, raw events and resource metrics are retained under `output/lab/`. Successful synthetic peer data is removed by default; failed peer data is retained for diagnosis. Saved profiling artifacts are not automatically deleted.

The local Codex automation **MDT daily network profiles** is scheduled for 04:00 America/Los_Angeles. The Mac must be awake with Codex running for the scheduled work to execute. It also checks that the background source watcher is running.

`daily` always runs the regression checks, three normal quick passes, and one sampled quick pass—even when code is unchanged. A failed pass stops the batch and remains visible in history. `output/lab/HISTORY.md` links every result and profile; `history.csv` provides all metrics for plotting. The daily batch deliberately contains different profiling modes, so compare its individual compatible summaries rather than passing the mixed batch to `compare`.

Regression command logs and outcomes are also retained under `output/lab/checks/` and linked from subsequent run metadata.

Each run contains `summary.json`, `result.json`, `warnings.json`, `environment.json`, `scenario.toml`, `events.jsonl`, `expected.json`, `resources.txt`, and `process.log`; profiling runs additionally retain the profile and symbol sidecar. A fatal setup error may prevent the inner result file, which the outer runner records as a failure rather than a pass.

Warnings cover setup, transfer, recovery, total workload time (including peer shutdown), full process time (including profiler finalization), and peak memory. They use the most recent ten comparable passing runs. A baseline needs at least three runs. Cohorts match the scenario, OS/architecture/hardware, compiler, build profile, backend and profiler mode/version. A change is flagged when it exceeds the larger of 25%, three robust standard deviations (median absolute deviation × 1.4826), and an absolute floor. Both unexpectedly slower and faster results are flagged for review. Run failures, including infrastructure failures, are always flagged.

These are investigation signals, not proof that code caused a regression. Repeat on an otherwise idle host, use at least three before/after runs, inspect profiles and raw events, and then make the smallest supported change. Do not relax durability, correctness checks, resource budgets or thresholds merely to obtain a passing graph. Profiled resource measurements include profiler overhead; compare them only with profiled runs.

## Initial validation

See the [local lab validation record](benchmarks/local-lab-2026-11-28/README.md) for passing native, 128-reader, short-soak and impaired-network results, the retained overload failure, and initial profile observations.

## References

- [Patchbay](https://github.com/n0-computer/patchbay) and [the matching Iroh 1.5.0 test patterns](https://github.com/n0-computer/iroh/blob/v1.5.0/iroh/tests/patchbay.rs).
- [Samply](https://github.com/mstange/samply).
- [Research and staged lab plan](explorations/0004_[_]_NETWORK_SIMULATION_AND_REAL_PEER_TESTING.md).
- [Earlier thousand-endpoint author-sync baseline](benchmarks/network-lab-2026-11-28/README.md), a different workload from this multi-provider lab.

The container options follow [Docker’s security-option documentation](https://docs.docker.com/reference/cli/docker/container/run/#security-opt). The lab does not use a privileged container.
