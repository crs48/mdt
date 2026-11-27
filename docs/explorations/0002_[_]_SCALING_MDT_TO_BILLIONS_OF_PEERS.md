# Scaling MDT to billions of peers

Date: 2026-11-26. Status: implementation and measurement in progress.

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

- [ ] Author-specific indexed sync with explicit replica retrieval; preserve legacy request compatibility.
- [ ] Tracker usage accounting and inventory refresh correction.
- [ ] Bounded seeding with conservative power/network policy and agent-visible configuration.
- [ ] Reproducible registry, storage and loopback benchmarks.
- [ ] Reproducible capacity and failure model, clearly labeled assumptions.
- [ ] Record measured results and follow-up infrastructure gates.

## Validation checklist

- [ ] No accidental transitive replication; explicit offline-author replica retrieval works.
- [ ] Scoped indexes survive migration and rebuild; blocked/private posts stay excluded.
- [ ] Capacity accounting survives duplicate inventory, expiry and reopen.
- [ ] Power policy and global transfer budgets enforced in runtime tests.
- [ ] Run appropriate integration tests and workspace checks.
- [ ] No synthetic traffic reaches public trackers or relays.

## Example agent workflow

```sh
mdt sync "$FRIEND_TICKET"                    # only the friend's own posts
mdt sync "$CUSTODIAN_TICKET" --author "$KEY" # explicit author's replica
```

Proposed directory records must identify immutable author keys, monotonic versions, expiry, inventory root/delta, transport endpoints and signature. Mutable Bluesky handles resolve to stable identity bindings; they do not partition storage. Provider claims remain hints until verified by retrieval.
