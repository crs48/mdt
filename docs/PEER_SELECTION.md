# Peer selection and cooperative sharing

MDT should prefer nearby responsive sources and give peers below an upload/download ratio of one more opportunities to serve. This is a soft scheduling preference, never a debt requirement or a reason to stop downloading. A high-ratio peer can still be the fastest or only available source. Phones retain their power, Wi-Fi, and foreground requirements.

## Implementation checklist

- [x] Persist local peer payload accounting independently of database caches.
- [x] Add a bounded, optional availability and contribution probe without changing signed tickets or the existing posts protocol.
- [x] Combine measured response time with a bounded ratio preference and randomized ties.
- [x] Use bounded hedged document retrieval and distribute independent attachments across providers, with retries.
- [x] Integrate the policy into tracker-assisted fetch and expose accounting to agents.
- [x] Verify fairness, latency tradeoffs, legacy fallback, media repair, and mobile limits with targeted tests.
- [ ] Verify the desktop contribution controls and mobile presentation in a browser.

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
