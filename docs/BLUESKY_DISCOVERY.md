# Bluesky fallback discovery

MDT uses public AT Protocol account records as an independent discovery route.
This work does not require an `@mdt.sh` bot or create public feed posts.

## Implementation checklist

- [x] Publish and verify bounded, signed, expiring per-device discovery records.
- [x] Refresh records independently of the tracker; respect seeding and opt-out.
- [x] Fall back to known Bluesky connections and verified cached peers.
- [x] Add bounded relay bootstrap discovery and agent-friendly CLI/API access.
- [x] Expose fallback state and settings in the app; update OAuth scope.
- [x] Test outages, tampering, expiry, limits, privacy, and peer/media sync.

```mermaid
flowchart TD
  Consent[Public discovery enabled] --> Publish[Refresh signed per-device AT record]
  Consent --> Primary[Try configured tracker]
  Primary -->|Unavailable| Friends[Read friends' records from their PDS]
  Friends --> Verify[Verify account, signing key, ticket and expiry]
  Friends -->|No known peers| Relay[Bounded relay bootstrap page]
  Relay --> Verify
  Verify --> Peers[Connect to verified MDT peers]
  Paused[Seeding paused] --> Remove[Remove this device's advertisement]
```

The record publisher uses `com.atproto.repo.putRecord`; readers use public
`com.atproto.repo.listRecords`. Bootstrap directory pages use
`com.atproto.sync.listReposByCollection`. Relay results are discovery hints, never
ownership proofs. Account records are checked at the DID's authoritative PDS.

## Device records

Each serving device upserts one record in `sh.mdt.actor.discovery`, keyed by
`<MDT author public key>.<Iroh endpoint public key>` (129 characters). Its shape is:

```text
{
  "$type": "sh.mdt.actor.discovery",
  "proof": { "claim": <mdt.identity/1 claim>, "signature": <Ed25519 signature> },
  "announcement": { "presence": <mdt.presence/1 presence>, "signature": <Ed25519 signature> }
}
```

This reuses MDT's domain-separated identity and presence signatures. The claim
binds the MDT signing key to a stable Bluesky DID. The presence binds the same key
to a signed Iroh ticket, creation time and expiry. Readers verify both signatures,
the ticket signature, matching authors/DID, the exact repository URI and record
key, and the current authoritative PDS. A copied claim in another account's
repository cannot establish ownership.

Presence expires after 15 minutes. Connected devices normally replace the same
record when less than five minutes remain; failed writes wait five minutes before
retrying. An explicit **Find people** action resets the retry timer. Independent
device keys avoid devices replacing each other's advertisements. The publisher
stores cleanup intent before writing and confirms success afterward, so a lost
response cannot prevent a later removal attempt.

Records contain public relay routes and endpoint IDs. Direct IP addresses,
private relay literals, non-HTTPS relay URLs and post inventories are rejected.
Records contain no private contact information. Each record is limited to 24 KiB;
PDS responses to 1 MiB. Readers support up to 16 identity keys and 32 device records
per account and report truncated account pages instead of claiming completeness.
These custom records use `validate: false` on write; MDT validates their schema
and signatures locally. Hosted Lexicon distribution is not required to read them.

## Fallback behavior

Record publication runs before the primary tracker check, so a tracker outage
does not prevent refreshing the backup. After primary failure, the app rotates
through small batches of known MDT follows, imported Bluesky relationships and
contacts' public Bluesky profiles. Account lookups also fall back when the main
tracker has no match. Verified tickets are cached without extending their signed
expiry. Discovery state and cursors use the filesystem-backed index and survive
database rebuilds.

When no known peers are available for a new user, a client requests two candidate
repositories from a relay, at most once every five minutes, retaining its cursor
and rotating between the default relays. It verifies their current records at
their PDS before connecting. Bootstrap candidates are never automatically
followed. A tick makes at most three peer connection attempts with ten-second
timeouts. Normal follow matching honors the automatic-follow setting, manual
unfollows and local blocks.

This recovers peer discovery and signed post/media transfer. It does not recreate
the main tracker's full-text search, public web pages, persistent post cache, X
bindings or global post-to-provider index. Collection directories are candidate
lists, not live-node inventories: expired/offline accounts may occupy pages and
finding a live peer may take multiple ticks. This is bounded client bootstrap,
not a claim of billion-peer capacity or complete relay coverage. AT Protocol
identity resolution, PDS availability and relay indexing remain dependencies;
the current identity resolver also uses Bluesky's public AppView to verify handles.

## Controls and credentials

Enable **Your network → Discovery settings → Use Bluesky as backup discovery**.
The checkbox defaults on within explicitly enabled public discovery. Existing
Bluesky grants need **Refresh sign-in** to add `repo:sh.mdt.actor.discovery`;
public reading works without that grant or any Bluesky login. No mention or feed
post is created. `@mdt.sh` can be the project's public account, but is not a
bootstrap dependency and does not need a bot. The registered project account is
[@mdt.sh](https://bsky.app/profile/mdt.sh), verified on November 28, 2026 as
`did:plc:s4f6sdnaeky2e5dszlssl75h`. This public identifier is documentation, not a
hard-coded discovery authority; clients resolve current handles and PDS locations.

The publisher obeys native seeding policy. A phone advertises only when seeding
is permitted, including power, unmetered Wi-Fi and foreground requirements.
Pausing seeding, disabling fallback or pausing discovery attempts to remove this
device's record. Opt-out is persisted even if remote removal fails. When a phone
suspends before it can remove a record, or a PDS is unavailable, readers stop
accepting the record at its signed expiry. Other devices' records remain intact.
Expiry makes a record unusable for discovery; it does not erase historical copies
from AT Protocol repositories, relays or archives.

```sh
mdt tracker https://tracker.mdt.sh
mdt login bluesky --handle alice.bsky.social --no-import
mdt discover
mdt network-status
mdt lookup bluesky alice.bsky.social
mdt bluesky-peers --limit 4
mdt bluesky-peers --relay https://bsky.network --cursor CURSOR --limit 4
mdt tracker https://tracker.mdt.sh --no-bluesky-fallback
```

Agent responses are JSON. `network-status` reports `progress.source`,
`primary_error` and `bluesky` publication status. `bluesky-peers` returns verified
`peers`, candidate `accounts`, `next` and `warnings`; limits are 1–10 accounts,
default four. It is an explicit public read, independent of automatic discovery
settings, and never follows or connects. `mdt schema` also exposes the
`bluesky_peers` RPC method and the `tracker_configure.bluesky_fallback` option.

## Verification boundary

Automated tests cover signatures, account/repository mismatches, expiry, private
addresses, record/page bounds, independent device keys, publication renewal and
retry, uncertain-write cleanup, seeding pause, opt-out, cache rebuild, and disabled
automatic sync. An outage test substitutes the verified PDS response boundary,
then runs real QUIC peer transfer of a signed post and attachment with the main
tracker unreachable. This is separate from live OAuth-authorized publication to
a real PDS, which still requires validation with the expanded grant.

November 28, 2026 checks:

- 77 tests passed across tracker (including server), social, API and peer transport;
  the existing disposable PostgreSQL/S3 integration test was not run.
- Strict Clippy checks passed for tracker/API/CLI, and the native app passed
  `cargo check -p mdt-app`. The frontend TypeScript and
  production build passed; Vite retains its existing large-chunk advisory.
- Browser checks with a fixture backend covered fallback status, enabling and
  disabling the backup, pause/cleanup feedback, refreshed sign-in dispatch and
  390-pixel mobile layout. Discovery checkboxes use the monochrome theme.
- After allowing the MDT binary through the local firewall, the CLI successfully
  read both default relay directories. Both returned empty discovery collections.
  Live `lookup bluesky crs.land` also completed against the authoritative PDS with
  the primary tracker configured to an unreachable loopback address; that account
  had no MDT records. These checks verify live reads, not discovery of an existing
  advertised peer. No real discovery record was published.
- A daemon-level check exposed stack overflow on Tokio's standard worker stack.
  Discovery phases now allocate their large futures on the heap. A regression
  test exercises the real local agent listener on an explicit 2 MiB worker stack;
  a second exercises the production fallback/publisher phases with no external
  services. The fix does not increase thread stack sizes or change TLS policy.
- After that fix and the firewall permission refresh, the rebuilt CLI completed
  a live discovery cycle with its primary tracker unreachable: `source=bluesky`,
  `status=fallback`, no warnings, and durable status available through the running
  agent API. Both relay reads and the `crs.land` PDS lookup also passed through
  that daemon. This used an isolated profile and local-only peer transport, with
  no signed-record publication. Live publication still requires refreshed Bluesky
  permission and verification.

For read-only connection diagnostics, `cargo run -p mdt-social --example
connection_probe -- HTTPS_URL` compares the production guarded transport with
default, HTTP/1 and TLS 1.2 diagnostic clients. It sends no account credentials,
requires a public HTTPS target, and does not alter production connection settings.

Sources: [record reads](https://github.com/bluesky-social/atproto/blob/main/lexicons/com/atproto/repo/listRecords.json),
[record writes](https://github.com/bluesky-social/atproto/blob/main/lexicons/com/atproto/repo/putRecord.json),
[collection discovery](https://github.com/bluesky-social/atproto/blob/main/lexicons/com/atproto/sync/listReposByCollection.json).
