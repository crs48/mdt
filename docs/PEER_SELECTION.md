# Peer selection and cooperative sharing

MDT should prefer nearby responsive sources and give peers below an upload/download ratio of one more opportunities to serve. This is a soft scheduling preference, never a debt requirement or a reason to stop downloading. A high-ratio peer can still be the fastest or only available source. Phones retain their power, Wi-Fi, and foreground requirements.

## Implementation checklist

- [x] Persist local peer payload accounting independently of database caches.
- [x] Add a bounded, optional availability and contribution probe without changing signed tickets or the existing posts protocol.
- [x] Combine measured response time with a bounded ratio preference and randomized ties.
- [x] Use bounded hedged document retrieval and distribute independent attachments across providers, with retries.
- [x] Integrate the policy into tracker-assisted fetch and expose accounting to agents.
- [x] Verify fairness, latency tradeoffs, legacy fallback, media repair, and mobile limits with targeted tests.
- [x] Verify the desktop contribution controls and mobile presentation in a browser.

```mermaid
flowchart LR
  Inventory[Providers claiming the requested content] --> Sample[Bounded randomized sample]
  Sample --> Probe[Concurrent availability and ratio probes]
  Probe --> Rank[Measured response time plus bounded fairness preference]
  Rank --> Post[Hedged document retrieval]
  Post --> Verify[Verify signature and content ID]
  Verify --> Media[Distribute independent media across peers]
  Media --> Hash[Verify each media hash]
  Hash --> Counters[Update local payload counters]
  Post -->|No usable source| Cache[Existing tracker cache fallback]
```

Ratios reported by remote peers are advisory. Authentication proves which endpoint supplied a hint, not that its counters are honest. New identities, resets, colluding peers, and fabricated counters prevent a globally enforceable ratio without a substantially different trust model. The preference must therefore be bounded, must not influence document verification, and must not become access control. A ratio of one is an aspiration for cooperative devices, not a guaranteed network outcome.

## Selection policy

Tracker-assisted `fetch` samples up to eight unique transport endpoints from the tracker's bounded list of at most twenty providers. Randomizing the sample and close scores avoids consistently selecting the first inventory entry. Sources reporting that they no longer have the public document are removed. Unknown or older peers remain eligible.

The optional `mdt/selection/1` ALPN accepts a 64-byte content ID and returns at most 256 bytes containing public availability, a smoothed ratio, and a dedicated-seeder flag. Signed tickets and the `mdt/posts/4` document protocol remain separate. The probe uses the existing serving admission, request, byte, mobile, and power limits. Unsupported or malformed hints fall back to ordinary retrieval. No precise totals, private inventory, IP-derived geography, contacts, or follower data are advertised.

Response time is measured locally across connection establishment and the availability response. It is an indication of useful responsiveness, not a claim of geographic distance or a throughput measurement. The score is:

```text
smoothed_ratio = clamp((uploaded_bytes + 64 KiB) / (downloaded_bytes + 64 KiB), 0.25, 4)
fairness        = 1 + 0.15 × log2(smoothed_ratio)
score           = (response_ms + 5) × fairness × random(0.9, 1.1)
```

Lower scores go first. The fairness component ranges from 0.7 to 1.3. The prior makes a new device neutral, rather than awarding a zero-ratio advantage to fresh identities. Explicit **Full + unmetered** desktop seeders are willing to contribute extra: their above-one penalty is removed, but a below-one preference can still apply. Automatic mode does not silently opt into this exception. Desktop settings expose this as **Dedicated seeder**, with the existing larger serving budgets; phones cannot bypass their OS conditions.

The probe phase lasts at most 750 ms and ends within 20 ms of the first willing response, often sooner when the sample has all answered. Offline candidates do not make fast sources wait for the normal connection timeout. The best document source starts first; a second can start after 25–150 ms if the first has not returned. At most two document transfers run at once. The first verified response wins, and canceled connections are closed.

Independent missing attachments can use two simultaneous downloads. Scheduling considers the initial score, active work, and bytes already assigned during this fetch. A missing or invalid attachment is retried at other sampled sources. Each file is verified against its signed hash and size. This distributes **whole attachments**, not chunks of one large file. The document phase has a 30-second deadline and the entire peer attempt a 90-second deadline. Existing tracker-cache fallback repairs anything still missing. A locally retained post can use peers to repair missing media without fetching its body again.

Manual ticket sync still contacts the explicitly requested peer; it has no alternate-provider list. This policy is bounded client-side selection, not a global fair scheduler, replica-placement algorithm, bandwidth reservation, or guarantee of service.

## Accounting and agents

Local counters live in `.mdt/private/network/traffic.toml`, outside public exports and independently of rebuildable SQLite caches. Checkpoints use atomic replacement and a file lock to merge process-local deltas. Dirty counters are checkpointed every ten seconds and on explicit node close; a crash or abrupt runtime teardown can lose the last interval. Failed checkpoints appear in the status response. Idle devices do not repeatedly rewrite the file.

Uploads count public payload bytes successfully written to the transport; downloads count complete verified documents/pages and media. These are approximate contribution metrics, not delivery receipts: canceled uploads can be counted even if the recipient did not retain the data. Probe traffic, empty responses, transport overhead, social imports, and tracker-cache transfers do not count. The raw ratio is undefined until a device has downloaded peer data; scheduling still starts at the neutral smoothed ratio.

`mdt seeding` includes `traffic.uploaded_bytes`, `traffic.downloaded_bytes`, `traffic.ratio`, `traffic.selection_ratio_milli`, and `traffic.checkpoint_error`. `mdt fetch ID` includes `peer_selection` with ranked candidates, observed latency/ratio hints, and document/media source endpoints. This is diagnostic information, not trusted identity evidence.

```sh
mdt seeding --mode full --network unmetered
mdt seeding --mode auto
mdt fetch POST_ID
```

## Validation and tradeoffs

Targeted tests cover contribution scoring, neutral newcomers, concurrent checkpoint writers, restart persistence, real loopback peer transfers, complementary-media repair, endpoint deduplication, unsupported/malformed hints, withdrawals, seeding-off behavior, hedged requests and cancellation, and an authenticated agent fetch on a standard 2 MiB Tokio worker stack. Existing replication and mobile power-policy tests also pass.

`cargo run --release -p mdt-net --example peer_selection` runs a deterministic allocation model. With four equal-latency peers, one initially at ratio 1 and three at 0, 393,216 further 1 KiB assignments brought their ratios to approximately **1.088, 0.972, 0.970, and 0.970**. The already-balanced peer received about 3% of those assignments, giving the others the opportunity to catch up.

With a 2 ms source and three 80 ms sources, the fast source retained the traffic even after its ratio reached 4. That is the intended speed escape hatch: balancing ratios does not justify a fortyfold latency increase. This small model evaluates allocation only, not internet throughput, actual connection overhead, churn, malicious peers, or billion-peer operation. Real-world tuning still needs multi-host latency, relay, throughput, energy, and load measurements.
