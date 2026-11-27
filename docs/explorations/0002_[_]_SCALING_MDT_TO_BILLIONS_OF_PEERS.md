# Scaling MDT to billions of peers

Date: 2026-11-26. Status: first bounded-client scaling pass implemented and locally validated; distributed scale-out remains proposed.

## Problem and executive summary

A billion registered accounts must not imply a billion connections, a billion-entry directory on a phone, or every participant keeping every post. MDT needs bounded clients, selective replication, partitioned discovery and independent custodians. Powered machines should contribute more; mobile devices must remain useful while intermittently connected.

This document separates changes implemented in this repository, local measurements, capacity calculations, and proposed infrastructure. No local benchmark validates a billion-peer deployment.

## Current state

- `mdt-net` uses authenticated Iroh transport with signed tickets. Transfers are resumable by metadata cursor; media presently retries whole files.
- Before this work, `Pull` exported every public post in a replica, allowing friend synchronization to copy unrelated authors transitively.
- `mdt-tracker` is one SQLite-backed directory, capped at 10,000 peers and 1,000,000 provider rows. The HTTP service allows 120 writes/minute globally. These protections are not production capacity targets.
- Every individual local publish retains signed Markdown, adjacent media, a journal record and SQLite index. Baseline: 1,000 small posts took 49.637 seconds; index rebuild 658 ms; 100 first-page reads 7 ms. No media, one warm run, M1 Max, release build.
- Core local storage is bounded to 100,000 posts, 512 MiB serialized documents and 512 MiB pooled media. It is not an archival node implementation.

## Recommended topology

```mermaid
flowchart LR
  Phone[Phone / leaf] --> Discovery[Several discovery operators]
  Phone --> CustodianA[Powered custodian A]
  Phone --> CustodianB[Independent custodian B]
  Desktop[Powered desktop] --> Routing[Partitioned routing overlay]
  Discovery --> Routing
  Routing --> CustodianA
  Routing --> CustodianB
  CustodianA <--> CustodianC[Custodian C]
  Search[Optional search indexers] --> CustodianC
```

Separate identity resolution, content routing, data custody, transport relays and search. A routing record says where content might be; it does not establish authorship or guarantee retention. Files and attachments remain independently verifiable.

```mermaid
sequenceDiagram
  participant P as Phone
  participant R as Routing operators
  participant C as Powered custodians
  P->>C: Signed post and content-addressed attachments
  C-->>P: Retention receipts (proposed)
  C->>R: Signed, expiring inventory deltas (proposed)
  P->>R: Find providers for author / post
  R-->>P: Bounded provider candidates
  P->>C: Pull selected author since cursor
  C-->>P: Bounded signed pages + requested media
  P->>P: Verify, retain files, update disposable index
```

## External research

- [libp2p Kademlia specification](https://github.com/libp2p/specs/blob/master/kad-dht/README.md): restricted peers can query in client mode; stable publicly reachable peers provide routing service. This is an architectural reference, not a decision to replace Iroh.
- [IPNI](https://docs.ipfs.tech/concepts/ipni/): content-provider indexing and signed advertisement chains are useful models for large inventories and lightweight delegated routing. MDT should avoid re-announcing every content hash on every heartbeat.
- [Android Doze](https://developer.android.com/training/monitoring-device-state/doze-standby) and [Apple background processing](https://developer.apple.com/documentation/backgroundtasks/bgprocessingtaskrequest): operating systems decide when background work runs. Charging does not turn a phone into an always-on server.

## Options and tradeoffs

| Option | Strength | Limitation |
| --- | --- | --- |
| Single tracker | Simple, current code | Central availability, throughput, abuse boundary |
| Independent sharded directories | Practical first expansion, cheap phone lookups | Need interoperable records, replication, failover, partition migration |
| DHT among eligible powered nodes | Distributes routing responsibility | Churn, Sybil/eclipse defense, NAT reachability, operational complexity |
| Global gossip to every device | Easy conceptual broadcast | Unbounded traffic and storage; unsuitable |

Recommendation: retain Iroh transport; implement bounded selective replication first. Add interchangeable routing providers and independent directories next, with a measured DHT pilot among powered nodes. Avoid requiring every phone to route or retain other people's full histories.

## Implementation checklist

- [x] Author-specific indexed sync with explicit replica retrieval; preserve legacy request compatibility.
- [x] Tracker usage accounting and inventory refresh correction.
- [x] Bounded seeding with conservative power/network policy and agent-visible configuration.
- [x] Reproducible registry, storage and loopback benchmarks.
- [x] Reproducible capacity and failure model, clearly labeled assumptions.
- [x] Record measured results and follow-up infrastructure gates.

## Validation checklist

- [x] No accidental transitive replication; explicit offline-author replica retrieval works.
- [x] Scoped indexes survive migration and rebuild; blocked/private posts stay excluded.
- [x] Capacity accounting survives duplicate inventory, expiry and reopen.
- [x] Power policy and global transfer budgets enforced in runtime tests.
- [x] Run appropriate integration tests and workspace checks.
- [x] No synthetic traffic reaches public trackers or relays.

## Example agent workflow

```sh
mdt sync "$FRIEND_TICKET"                    # only the friend's own posts
mdt sync "$CUSTODIAN_TICKET" --author "$KEY" # explicit author's replica
```

Proposed directory records must identify immutable author keys, monotonic versions, expiry, inventory root/delta, transport endpoints and signature. Mutable Bluesky handles resolve to stable identity bindings; they do not partition storage. Provider claims remain hints until verified by retrieval.

## Implemented results

See [the performance report](../PERFORMANCE.md) and [raw measurements](../benchmarks/2026-11-26/README.md) for the complete conditions and reproducible commands. In the local fixture, tracker refresh median fell from 30.620 ms to 0.278 ms, and 100 unchanged sync ingests fell from 4,399 ms to 4.080 ms after suppressing no-op journal writes. A real 33-endpoint loopback run replicated 2,048 selected posts durably in 31.012 seconds. These measurements do not instantiate millions of peers.

The default sampled regional outage left 5.076% of co-located three-copy objects unavailable versus 0.257% with domain-diverse copies. Hot-object cache expansion reduced the busiest modeled provider from 41,487 to 881 assigned requests, while increasing moderate tail load. More copies cost more storage and traffic, and independence matters as much as count.

## Findings: accounts, devices, custody, and discovery

### Bounded topology

An account is an identity; a device is an intermittent participant; a custodian accepts explicit storage obligations. These populations differ. Avoid per-account sockets: devices keep a small number of useful connections and bounded routing caches. Leaf clients choose a few independent discovery providers and custodians; eligible routing nodes maintain a structured overlay with bounded buckets. Kademlia's logarithmic lookup behavior is a design reference, not a measured MDT property. An Iroh connection establishes transport; it does not implement a distributed content index.

Start with several independently operated directories exposing the same signed records. Partition by hashed immutable author/object keys with versioned shard maps and overlap during migration. Replicate directory partitions across independent operators. Bootstrap configuration must include several operators plus saved tickets/LAN/manual exchange; `mdt.sh` and `mdtweet.com` are convenient defaults, not authority over authorship. Two domain names pointing to one service are not independent failure domains.

Use author-feed manifests, content-addressed posts/media and monotonic signed inventory deltas. Separate liveness heartbeats from inventory updates: repeating all historical IDs every minute is prohibitively wasteful. Include explicit withdrawals, expiry and maximum record sizes. A provider can lie about availability; signatures authenticate the claim, not successful custody. Verify downloads and penalize failed claims locally. Do not put full follower graphs or address books in routing records.

### Custody and hot content

A proposed custody receipt commits an identified provider to retaining a particular manifest until an expiry, within a negotiated byte budget. It needs renewal, repair and verifiable possession probes. Receipt checks cannot manufacture disk space or guarantee a hostile provider will respond. Record actual replicas before reporting durable network publication; today's `public_local` status remains correct until that protocol exists.

Place copies across operators, regions and households, not simply three device IDs. One person's laptop, phone and home server often fail together. Sybil/eclipsing nodes can fabricate distinct keys, so diversity requires admission/reputation and operator information in addition to cryptography. Begin with user-selected/trusted custodians and test adversarial routing separately. Three replicas are an illustrative starting point, not an availability guarantee.

Readers should fetch hot content from expanded, capacity-aware caches. Sending every follower to the original author or a single “latest” provider recreates a bottleneck. Add provider selection with randomized candidates, observed success/latency, load hints and diversity; self-reported power/capacity is not trusted evidence. Seed budgets implemented here govern local serving, not distributed placement. Neither adaptive hot replication nor remote seeder ranking is implemented yet.

Cold content needs explicit retention funding or donated capacity, expiry policy, repair and deletion/tombstone semantics. “Everyone contributes a little” does not guarantee every old attachment survives. Archive operators remain useful and optional. Erasure coding may reduce cold-storage overhead later; whole replicated files are simpler for v1 and small posts.

### Phones and power

```mermaid
stateDiagram-v2
  [*] --> Light: unknown power or network
  Light --> Powered: auto + external power + declared unmetered
  Powered --> Light: battery or metered/unknown
  Light --> Off: explicit off
  Powered --> Off: explicit off
  Off --> Light: resume conservative serving
  Light --> Provisioned: explicit full + unmetered
  Provisioned --> Off: explicit off
```

This is the implemented local policy, not a mobile lifecycle controller. macOS and Linux power detection feeds a shared upload limiter; unknown platforms stay light in auto mode. Full mode is an explicit override for a provisioned host. Metering is declared, not detected. The app does not yet subscribe to native iOS/Android power, low-power, thermal, network-cost or suspend/resume events. Those integrations are required before claiming battery-safe mobile background operation. Large transfers need chunked content hashes and range resumption so a sleeping phone does not repeatedly download the beginning of a video.

### Search and agents

A phone's SQL index stays local and rebuildable. Optional indexers provide broader search over data they actually retain; there is no guaranteed universal network search or universal AI context. Agents query bounded pages and fetch selected verified files through the CLI. Keep search availability independent from document authenticity and peer retrieval. A network outage should not prevent an agent from reading or signing local files.

## Capacity model assumptions and interpretation

`scripts/model-network-scale.py` uses explicit parameters and constant-size sampling; it does not allocate a billion network nodes. Defaults: 1.2 devices/account; 10% concurrently online; 15% of online devices eligible powered seeders; 90% custodian availability; 20% daily active accounts; one new post and 100 views per active account/day; 1 KiB Markdown; 25% of posts carrying 2 MiB media; three retained copies; 90-day retained window. These are scenario assumptions, not observed MDT behavior.

At one billion accounts, this scenario implies 120 million concurrently online devices and 18 million online seeders. Current one-minute discovery would generate 2 million heartbeat requests/second before inventory, identity, search or post writes. A hypothetical five-minute heartbeat replicated to three directories still requires 1.2 million writes/second. Assuming an unproven future shard handles 2,000 writes/second and operating at 50% utilization implies 1,200 shards. This calculation sizes future experiments; it is not a capacity promise or a plan to run 1,200 copies of the current HTTP server.

The same scenario generates about 28.37 PB of retained data across three copies and roughly 10.51 PB/day of view delivery before caching deductions. Mean retained storage per assumed custodian is only about 1.42 GB for this 90-day slice, but averages hide popular posts, unequal hardware and long-term archives. At 20% relay fallback, modeled relay egress alone is 24.32 GB/s before transport overhead. The modeled average already exceeds today’s 512 MiB media pool: a real custodian role needs configurable disk quotas, eviction and retention accounting; full seeding mode only raises serving limits. Media, retention, relay dependence and skew dominate the economics; small text signatures do not.

The model explicitly excludes graph/index overhead, repair traffic, subscriber-local copies and unbounded history. Repeat with different media sizes, active fractions, replicas and retention windows; validate assumptions with consented real telemetry before capacity planning. A trillion keys in a hash space is not the same as a trillion healthy storage providers.

## Failure and popularity sample 🧪

The reproducible default samples 100,000 objects over 10,000 candidate custodians in 20 equal failure domains, with independent 90% per-peer availability and one failed domain. It compares three same-domain copies with three domain-diverse copies. It also allocates 200,000 Zipf-distributed reads over 10,000 objects, comparing the initial copies with 64 additional already-populated caches for each of the 100 hottest objects.

Results are a placement/load snapshot. The model has no packets, routing convergence, queue time, repair process, bandwidth or energy measurements; hot caches are assumed already populated. It neither demonstrates an availability SLA nor tests MDT transport at 10,000 nodes. In particular, increasing caches can reduce the hottest peer while increasing the number of moderately loaded peers. Inspect both tail load and total overload, not only an attractive average.

## Staged implementation gates

| Gate | Required evidence before expanding |
| --- | --- |
| Local bounded client (this change) | Scoped sync, indexed lookup, upload budgets, recovery and real loopback peers |
| Independent directory pilot | Signed expiring discovery records, multiple operators, failover, stale-record handling, bounded responses, fair admission, jitter/backoff, monitoring |
| Custody pilot | Negotiated retention, verified receipts, quotas/GC, media chunks, repair, author-offline and operator-outage recovery |
| 10,000 live processes across hosts | Relay/NAT matrix, p95/p99 transfer, memory/CPU, queue rejection/retry, hot-author workloads, churn and correlated failures; never a public-service load test |
| Million-account routing fixture | Partition placement/migration, provider deltas and withdrawals, cold/hot lookups, adversarial keys, failure recovery; still distinguish records from real online devices |
| Mobile field validation | Physical iOS/Android devices, charging vs battery, metered transitions, background suspension, thermal pressure, battery drain and interruption/resumption |
| Regional scale-out | Independent relay/discovery operators, canary capacity gates, measured replica retention, cost/GB and abuse budgets before broad rollout |

### Deferred implementation checklist

- [ ] Multiple discovery providers with signed versioned records, failover and no single mandatory bootstrap.
- [ ] Authenticated/per-client admission and backpressure/retry-after protocol; prevent one public peer consuming all seeding budget.
- [ ] Custody receipts, independent placement, retention repair, withdrawal and cache eviction.
- [ ] Chunked resumable media and range verification.
- [ ] Native mobile lifecycle and power/network-cost bridges; adaptive background sync scheduling.
- [ ] Sharded or DHT routing pilot, provider selection and hot-content replication.
- [ ] Search/indexing, relay economics, privacy leakage, deletion/moderation and Sybil/eclipse exercises.

### Additional primary reference

[Iroh hosting and relay architecture](https://www.iroh.computer/services/hosting): direct traffic and relayed traffic have different infrastructure requirements. Public relay defaults are useful for development; operating a large MDT network requires measured relay capacity and independent operators. Keeping Iroh does not commit MDT to one relay operator.
