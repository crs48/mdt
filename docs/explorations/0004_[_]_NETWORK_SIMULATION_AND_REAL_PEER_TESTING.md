# 🧪 MDT network simulation and real peer testing

Research date: 2026-11-28. Status: recommendation and initial measurements; the proposed lab runner is not implemented. The user wants inexpensive tests with hundreds or thousands of peers, followed by multi-day tests on real machines and occasional cloud runs.

## Executive summary

Start on the existing Mac. It has an Apple M1 Max, 10 CPU cores, and 64 GiB RAM. Its current Docker Desktop Linux VM has 10 virtual CPUs and about 15.6 GiB RAM. The real loopback test passed with **1,001 endpoints**, **8,000 durable post copies**, and about **754 MiB peak process RSS**. Only four clients transferred simultaneously, all inside one process; separate daemons and busier virtual networks need their own measurements.

Use four complementary levels:

| Level | Initial population target | What it answers | Main limitation |
| --- | --- | --- | --- |
| Deterministic event model | 1,000–100,000 modeled peers; increase after profiling | Selection fairness, load distribution, churn, replication policies | Does not execute sockets, crypto, or durable storage |
| Real endpoints on one machine | 32 → 128 → 1,000, then find the measured ceiling | Actual transport, verification, filesystem/index costs, resource growth | Shared runtime, disk, kernel and power failure domain |
| Linux virtual network | 16 → 64 → 256 → 1,000 real peers, subject to capacity gates | NAT, loss, queues, partitions, relay fallback, throttling | Emulated links and shared hardware; no physical mobile lifecycle |
| Physical LAN plus short WAN runs | 3–5 physical hosts; many peers per host | Long-duration resource growth, machine failures, real links and OS differences | A few failure domains do not establish global availability |

These population ranges are proposed targets, not measured capacity promises. Keep population, active connections, offered requests/second, and bytes/second as independent controls. A thousand mostly idle peers and a thousand simultaneous video uploads are different experiments.

## Current state in the repository

- [`swarm_benchmark.rs`](../../crates/mdt-net/examples/swarm_benchmark.rs) runs real loopback Iroh endpoints with separate persistent profiles in one Tokio process. It transfers one author's small Markdown posts from one seeder to every reader, excludes unrelated authors, and checks duplicate sync. It has no tracker, relay, media, churn, or new multi-provider selection calls. Four downloads run simultaneously; per-reader timing begins **after** acquiring a concurrency permit. Whole-process time includes setup and teardown; the reported transfer interval does not.
- This investigation raises that benchmark's reader limit from 128 to 1,024 while preserving the former maximum of 32,768 post copies. Defaults and concurrency remain unchanged. This is a benchmark-only change.
- [`peer_selection.rs`](../../crates/mdt-net/examples/peer_selection.rs) currently models four providers using the actual scoring function. It does not simulate request queues, packet loss, discovery, repair, or churn.
- [`model-network-scale.py`](../../scripts/model-network-scale.py) has capacity arithmetic and a 10,000-custodian placement/load sample. Its billion-account arithmetic is not a billion-peer runtime test.
- Existing network/API integration tests cover signed transfers, media repair, fallback, withdrawals and serving policy. [`PERFORMANCE.md`](../PERFORMANCE.md) lists previous measurements and missing evidence.
- `Node::start(..., true)` binds only `127.0.0.1` and disables public relays/discovery. `false` uses Iroh's public defaults. Neither is the right configuration for isolated, routable lab namespaces. Add an explicit lab transport configuration before a virtual-network stress run.
- Production discovery wakes approximately every 45–75 seconds. The tracker defaults to **120 writes/minute**, **10,000 peer records**, and **1,000,000 provider records**. A thousand announcing peers can hit admission limits before CPU capacity. Test current limits as a behavior, then use explicitly documented limits in a separate private capacity experiment.
- Full desktop serving permits 16 incoming connections, 600 requests/minute and 64 MiB/minute sustained payload budget with a larger burst. Those are intentional policy limits. Do not silently disable them and call the result normal MDT throughput.

## Local evidence

Raw outputs, commands, environment and measurement boundaries live in [the benchmark record](../benchmarks/network-lab-2026-11-28/README.md). Initial runs use eight posts per author and four concurrent readers:

| Endpoints | Verified durable copies | Transfer interval | Whole-process wall time | Peak process RSS |
| ---: | ---: | ---: | ---: | ---: |
| 33 | 256 | 5.262 s | 11.45 s | 46.11 MiB |
| 129 | 1,024 | 21.243 s | 40.84 s | 116.14 MiB |
| 1,001 | 8,000 | 165.999 s | 297.09 s | 753.95 MiB |

The three runs have similar aggregate durable-copy rates, around 48–49 copies/s. This demonstrates that a thousand co-resident endpoints are feasible for this bounded workload on the existing Mac; it does not measure internet bandwidth, standalone-daemon memory, or a thousand concurrent streams. RSS excludes kernel socket/page caches, filesystem allocation, and independent application processes. Do not multiply a shared-process average by a proposed standalone-daemon count to size hardware.

## External research

**Patchbay is the first candidate.** It is a Rust network-emulation library from the Iroh organization, using Linux namespaces, `tc` and `nftables`. It supports NAT/firewall configurations, link impairment and network changes, with a TOML topology option. It requires Linux, including inside a VM; its namespace permissions need a compatibility check. Pin a tested version. [Patchbay](https://github.com/n0-computer/patchbay).

This is unusually relevant: MDT is locked to Iroh **1.5.0**, whose own tests use **Patchbay 0.7** and exercise relay, NAT, degraded links and uplink changes. Reuse those test patterns and a private relay instead of developing a separate QUIC emulator. This establishes integration precedent, not a successful MDT lab run. [Iroh 1.5.0 tests](https://github.com/n0-computer/iroh/blob/v1.5.0/iroh/tests/patchbay.rs).

**Containerlab** is a useful alternative for managing container and router topologies, particularly when inspecting interfaces manually. Its network impairment commands support delay, jitter, loss and rate limits. On macOS it runs through Linux; prefer native ARM64 application images. It is an alternative topology backend, not a second mandatory orchestrator. [Impairments](https://containerlab.dev/cmd/tools/netem/set/), [macOS guidance](https://containerlab.dev/macos/).

**Shadow** can execute real Linux applications in a discrete-event network with simulated TCP/UDP, but its syscall coverage is incomplete. Do not assume its UDP support makes MDT/Iroh compatible. Treat it as a later compatibility spike if namespace scaling becomes a bottleneck. [Shadow guide](https://shadow.github.io/docs/guide/).

**Toxiproxy** is TCP-oriented. It can help with tracker/database HTTP or TCP failure tests, but should not be the primary tool for Iroh's UDP/QUIC data path. [Toxiproxy](https://github.com/Shopify/toxiproxy).

## Recommended architecture

Create one small Rust `mdt-lab` runner, initially as a workspace development tool. Keep scenario definitions in TOML and results in JSON/JSONL. Separate the workload and expected-result ledger from transport and deployment adapters. Shared model code should reuse `mdt_net::selection::score` so experiments do not drift from the shipping policy.

```mermaid
flowchart TD
  Scenario[TOML scenario and random seed] --> Runner[Workload scheduler and expected-result ledger]
  Runner --> Model[Deterministic event model]
  Runner --> Loopback[Real MDT nodes on loopback]
  Runner --> Linux[Real MDT nodes in Linux namespaces]
  Runner --> Remote[Same workload on physical or cloud hosts]
  Linux --> Faults[NAT, latency, loss, queues and partitions]
  Remote --> Faults2[Process, machine and WAN failures]
  Model --> Report[Versioned results and comparison report]
  Loopback --> Report
  Linux --> Report
  Remote --> Report
```

Keep all data synthetic. Each peer gets a separate identity and profile. A lab mode must explicitly bind routable lab addresses, use only configured private discovery/relay services, and prevent fallback to public infrastructure. A lab TLS trust root must be scoped to the lab; do not disable certificate validation globally. Separate the controller connection from the links being impaired.

For local durability tests, use the VM's native disk or a Docker named volume; report macOS bind-mount results separately. Preserve normal fsync and database durability. An optional tmpfs profile can isolate transport costs, but label it as non-durable and do not compare it directly with durable throughput.

### Stage 1: characterize cost before scaling

Measure 1/32/128/256/512/1,000 endpoints, then separate processes, with identical data and request schedules. Measure creation time, idle CPU, RSS/PSS where available, process/thread counts, file descriptors, socket buffers and disk growth. Increase active transfers independently: 1/4/16/64, spreading sources when their normal admission limits are reached. Repeat warm and cold trials at least three times.

Keep the load generator within capacity. Record scheduled start, actual start, queue delay and completion separately. Use an open-loop offered rate with a bounded queue; account for dropped and timed-out work instead of stopping the clock while the system is busy. A closed-loop client can make an overloaded server look deceptively healthy by sending fewer requests.

Count selection probes separately from content transfers, including rejected probes and requests. The new selection phase can contact up to eight providers; a hot post with very few replicas can consume their request budgets even when the actual Markdown payload is tiny.

In the virtual network, validate achieved delay/rate/loss before trusting workload results. Applied per-link delays are not automatically end-to-end RTT; shaping both directions can double the intended value. Compare single-host results with a split-host run at the same offered load. If timing changes because the generator is saturated, label the earlier measurement host-limited.

### Stage 2: scenarios that matter to MDT

| Scenario | Variables and faults | Measurements and invariants |
| --- | --- | --- |
| Fair selection | Equal-latency group, regional groups, dedicated seeders, false ratios, legacy hints | Ratio distribution, upload concentration, successful bytes, p50/p95/p99 latency versus latency-only policy |
| Busy content | Skewed popularity, many readers, different replica counts | Admission rejection, retry amplification, fairness within eligible comparable peers |
| Mixed media | Small posts, images, 10–50 MiB files; sources with complementary attachments | Verified bytes/s, time to complete post plus media, canceled/redundant bytes, pending media |
| Imperfect links | Delay/jitter, 0/1/5% loss, asymmetric bandwidth, reordered packets, MTU changes | Completion probability by deadline, tail latency, goodput, queueing and retransmissions |
| Churn | Peers sleep/wake; 10/30/50% offline; whole household/region unavailable | Discovery staleness, failed fetches, recovery time, missing replicas |
| NAT and relays | Different NAT behaviors, UDP blocked, forced relay, relay interruption | Direct/relayed path, transition time, egress and recovery; never assume a VPN path demonstrates hole punching |
| Tracker interruption | Pause/restart tracker, expired provider records, admission limit reached | Fetch behavior with known tickets versus discovery; error classification and bounded retries |
| Restart and storage | Kill a process during writes, restart same profile, bounded disk-full injection, cache rebuild | Acknowledged content survives, signatures/hashes valid, rebuilt public view correct, no withdrawal reappears in public feeds |
| Long idle and active soak | Sustained workload followed by idle periods | Memory/fd/thread/disk growth, CPU wakeups, recoverable failures, queue stability |

Use fixed seeds and replayable event traces; kernel scheduling means real-network runs are not bit-for-bit deterministic. Run paired policy comparisons on the same generated workload and multiple seeds. There is no meaningful global target that every mobile device must upload as much as it downloads: compare the opportunity given to peers that actually possess the data and are currently willing to serve it.

Test source availability separately from endpoint uptime, successful durable delivery, and retained-copy durability. A reachable peer can lack an attachment; a stopped tracker can leave established peer connections healthy. Report failure causes and denominators separately. More co-located virtual peers do not create more independent failure domains.

Automatic placement, custody repair and large-file chunk resumption are not implemented. Tests should expose those gaps rather than crediting the system with modeled features it does not have.

### Stage 3: hours, days and weeks

Progress from 30-minute runs to 6 hours, 24 hours, 72 hours and a 7-day soak; expand only when the previous step passes. Use a dedicated machine for unattended work. A supervisor starts the runner, checkpoints its event ledger, bounds logs/artifacts and disk use, and records every restart. Restarting a failed peer must not erase its failure from the report. Stop a run on an invariant violation, preserve the failure bundle, and distinguish an interrupted run from a passed run.

The event model can advance simulated time quickly. Real transport and machine soaks should use wall-clock time so timer expiry, idle connections and resource growth are exercised. A successful week is useful evidence, not proof of indefinite durability or a global availability SLA.

```mermaid
stateDiagram-v2
  [*] --> Baseline
  Baseline --> Warmup: capacity and isolation verified
  Warmup --> SteadyLoad
  SteadyLoad --> InjectFault
  InjectFault --> Recover
  Recover --> VerifyFiles
  VerifyFiles --> SteadyLoad: invariants pass and time remains
  VerifyFiles --> PreserveFailure: invariant fails
  SteadyLoad --> FinalRebuild: duration reached
  FinalRebuild --> Report
  PreserveFailure --> Report
  Report --> [*]
```

Keep a controller-side ledger of acknowledged post IDs and attachment hashes. At checkpoints, verify retained files and reconstruct a fresh cache using the real library rebuild path. Include revisions and withdrawals in expected views. Keep some peers offline through revisions/withdrawals and reconnect them later. Measure existing behavior; define bounded convergence criteria before claiming a pass.

`SIGKILL` tests process-crash recovery, not physical power-loss durability: the kernel can still flush cached writes. VM termination and actual power interruption are distinct later tests. Use only disposable lab data for power-cut experiments. Keep the controller and reference ledger on a machine outside the failure being injected. Physical phones are still required for suspend/resume, Wi-Fi/cellular transitions, charging and thermal behavior.

## Physical hardware: a small heterogeneous lab

Do not purchase several Macs just to obtain more logical peer identities. First establish the local memory and throughput curves. A useful later setup is:

| Host | Suggested role | Why |
| --- | --- | --- |
| Existing M1 Max Mac | Native macOS client plus interactive development | Already available; preserves macOS-specific coverage |
| One Linux mini PC with 32–64 GiB RAM and an SSD | Always-on controller and bulk virtual peers | Proposed sizing, subject to measured per-process cost; native namespaces and resource controls |
| One or two modest ARM/Linux devices with SSD storage | Constrained seeders and independent failure targets | CPU, storage and architecture diversity; a Pi-class board is a candidate |
| Existing iPhone and Android phone when available | Actual mobile lifecycle tests | Desktop limits cannot reproduce mobile OS suspension |
| Optional dedicated Mac mini | Unattended native macOS soak | Useful if the current Mac cannot stay dedicated, rather than necessary for peer count |

A Pi lab needs a suitable PSU, cooling, case, Ethernet and storage in its cost comparison. Raspberry Pi documents SSD connectivity and active cooling/power recommendations. Its November price notice also shows why old launch-price comparisons are unreliable; choose lower-memory boards or a used mini PC after obtaining current full-kit quotes. [Pi 5 specifications](https://www.raspberrypi.com/products/raspberry-pi-5/), [2026-11-02 price notice](https://www.raspberrypi.com/news/price-rises-for-some-16gb-raspberry-pi-products/).

Start with wired Ethernet for repeatable tests, then add Wi-Fi impairments and real wireless clients. A managed switch/VLANs can isolate the lab; a separate router can model an actual household NAT. Machines on one switch still share an ISP and often power, so add one remote household or a few cloud endpoints before drawing WAN reliability conclusions. Run persistent baseline data on SSD; test microSD deliberately as a separate storage class if it matters to supported users.

Measure energy with a wall meter. For illustration, an aggregate measured 30 W used for 30 days is 21.6 kWh; at an assumed $0.20/kWh it costs $4.32. This is arithmetic, not a power measurement or a local electricity tariff. Include purchase price, accessories and maintenance when comparing a month of cloud with owned hardware.

## Cloud: occasional reachability tests and measured overflow

Use a few ordinary Linux VMs with multiple peers per VM. A 3–6-host pilot across regions can test WAN paths and independent host failure at much lower cost than renting one VM per peer. Use a private lab tracker and relay. Reuse the scenario and result format on local, physical and remote hosts; optional Pulumi provisioning should create ordinary VMs and a teardown deadline. Kubernetes is unnecessary for the first lab.

As a dated price example, DigitalOcean lists a 4 GiB/2 shared-vCPU bundled VM at $0.03571/hour and an 8 GiB/4 shared-vCPU VM at $0.07143/hour. Six of the former for six hours cost about **$1.29 compute-only**; six of the latter cost **$2.57**. Three 4 GiB machines for 72 hours cost **$7.71 compute-only**. These are small-host pricing examples, not promises that those instances can run 1,000 busy peers. Dedicated CPU instances are useful when shared-CPU variation obstructs comparisons. [Current pricing](https://www.digitalocean.com/pricing/droplets).

Egress needs a separate budget: DigitalOcean prorates transfer allowance by runtime and charges $0.01/GiB above the pooled allowance. A short-lived VM does not receive its full advertised monthly transfer allowance. Six 4 GiB VMs used for six hours accrue about 214 GiB in total under the documented bundled-plan rule. [Bandwidth billing](https://docs.digitalocean.com/platform/billing/bandwidth/).

At a sustained aggregate 100 Mbit/s, 24 hours transfers approximately 1.08 TB decimal before considering protocol overhead. Relays add another outgoing leg; sum traffic by billed interface. Start WAN trials with explicit duration and byte caps. A run must have automatic teardown that also works when the controller fails, plus a way to find tagged orphan resources. No cloud machines were provisioned for this research.

Hetzner is another candidate to quote for bulk CPU/RAM, subject to region availability and traffic terms. Prefer fresh provider quotes to hard-coded historical prices. [Official cloud offering](https://www.hetzner.com/cloud/cost-optimized/).

Railway remains useful for the tracker. For packet-level labs, prefer machines where we control Linux namespaces, UDP and routing; Railway's documented public networking is HTTP/HTTP2 plus a TCP proxy, which is not evidence of a general-purpose packet lab. [Railway networking](https://docs.railway.com/networking/public-networking/specs-and-limits).

## Example scenario and interface

The following is a **proposed** runner schema, not a command available in MDT today:

```toml
format = "mdt.lab.v1"
seed = 20261128
backend = "linux-namespaces"
peers = 256
duration_seconds = 1800
max_active_fetches = 32
max_offered_fetches_per_second = 10
max_queued_fetches = 256

[data]
posts = 1000
media_fraction = 0.2
max_media_bytes = 10485760
durable = true

[isolation]
public_discovery = false
public_relays = false

[budget]
memory_mib = 8192
disk_gib = 20
network_gib = 10

[[events]]
at_seconds = 600
action = "disconnect"
cohort = "household-a"

[[events]]
at_seconds = 900
action = "reconnect"
cohort = "household-a"
```

The future CLI should return a run ID, seed, git revision, environment, offered/completed/failed counts, resource summaries, and artifact paths. A machine-readable exit status distinguishes invariant failure, resource ceiling and infrastructure failure. Keep raw per-request timing and fault events so aggregate p99s can be audited.

## Implementation checklist

- [x] Inspect existing transport, benchmarks, policy budgets and tracker limits.
- [x] Compare upstream-compatible virtual networking tools and cloud costs.
- [x] Run larger real-loopback baselines with peak RSS measurement.
- [x] Extend the population guard while preserving the total-work ceiling.
- [x] Finish and record the 1,000-reader baseline: 8,000 durable copies, duplicate retry empty, normal serving budgets retained.
- [ ] Add explicit private lab transport/relay/discovery configuration.
- [ ] Build a two-peer Patchbay compatibility test, including a local TLS relay.
- [x] Add a shared TOML scenario and JSONL result/expected-data ledger.
- [ ] Add process-per-peer and open-loop workload modes, using the real `fetch_from` path.
- [ ] Add deterministic event-model sweeps using the production selection score.
- [ ] Add bounded fault injection, calibrated network shaping and restart/rebuild oracles.
- [ ] Add a 256-peer virtual-network ramp, then 1,000 if resource gates pass.
- [ ] Add a supervised physical soak and optional remote-host/Pulumi adapter.

## Validation checklist and decision gates

- [x] Confirm loopback fixtures avoid public trackers and relays.
- [x] Preserve normal durable writes and duplicate-ingest checks.
- [ ] Measure separate-process overhead before choosing hardware or cloud sizes.
- [ ] Verify DNS/relay/identity isolation and no unexpected public egress in the Linux lab.
- [ ] Validate imposed link conditions against measurements, including RTT directionality.
- [ ] Run repeated paired policy trials and account for queued, rejected and canceled work.
- [ ] Pass crash/restart and fresh-cache reconstruction with an external expected-data ledger.
- [x] Verify withdrawals stay excluded from public results after recovery.
- [ ] Show stable post-warmup resource trends for 24 hours before a week-long soak.
- [ ] Demonstrate direct and forced-relay paths on multiple real networks.
- [ ] Measure physical mobile behavior separately from emulated network conditions.
- [ ] Produce a priced, bounded run plan before any cloud launch or hardware order.

The immediate next implementation is a small isolated Patchbay proof, followed by a repeatable workload runner. The current Mac can be used first; more machines should buy distinct failure domains or measured capacity, not merely a larger peer-count label.

## References

Primary links appear beside the claims they support above. The maintained repository references are [performance and scale](../PERFORMANCE.md), [peer selection](../PEER_SELECTION.md), [mobile policy](../MOBILE.md), and the [hosting exploration](0003_[_]_PORTABLE_TRACKER_HOSTING_FROM_PERSONAL_NODES_TO_GLOBAL_INDEXES.md). Record provider prices and upstream library versions again when implementing or provisioning the lab.

## Local lab implementation follow-up

The [local testing guide](../LOCAL_TESTING.md) now documents real multi-provider fetching with signed Markdown/media checks, bounded native and Linux namespace scenarios, source-change monitoring, and retained daily profiles. The Linux IPv4 run verifies transfers with configured delay/loss/shaping and a provider link interruption. Restart tests preserve the file/journal source of truth while deleting SQLite and confirm withdrawal visibility after rebuilding.

Private relays, NAT/IPv6, calibrated network-condition measurements, process-per-peer/open-loop workloads, crash injection, and multi-day resource-trend evidence remain open. Configured impairments and an orderly restart are not substitutes for those tests.
