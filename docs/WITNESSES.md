# Community witnesses

A witness records when it verified an author-approved public post. Readers
choose three independent witness keys for one community. Two valid observations
of the same immutable post establish the earliest supported deadline. MDT keeps
three times separate, in Unix seconds.

| Field | Meaning | Can satisfy a deadline? |
| --- | --- | --- |
| `created_at` | The author's date, including imported history | No |
| `first_seen_at` | When this profile first retained the post | No |
| `witnessed_at` | Second-earliest valid observation by distinct pinned witnesses | Yes |

For example, if the three witnesses report 2001, 10:04 today and 10:06 today,
the verified time is 10:04 today. With just the latter two receipts it is
10:06. Missing evidence means the deadline is unproven. Never substitute the
author's date or the time of a later archive batch. Older profiles without
a journaled observation can report the time of local indexing for
`first_seen_at`.

This proves that at least one honest witness had seen the signed post by that
time, assuming at most one dishonest witness and accurate honest clocks. It
cannot establish the exact instant of creation, continuous availability, or
that every reader saw the same set of posts. Two colluding operators can
backdate evidence. Choose separate operators and clock sources. Different
URLs and keys alone cannot establish independence.

A [community subscription](TRACKER.md#community-trackers) pins one tracker
for browsing and optional sharing. It never populates a three-key policy.
An upload acknowledgment, a public-cache receipt and a signed author batch
each serve different purposes. None supplies a quorum time. Compaction
keeps the post ID stable, so verified witness receipts still apply to the
same post after its proof changes.

## Run a small community witness

Start from [the garden configuration](../deploy/witness/tracker.toml).
This example binds loopback, accepts only explicitly submitted posts containing
the exact, case-sensitive, whitespace-delimited word `#garden`, caps the log
at 100,000 entries and budgets 60 writes per minute. The default tracker
configuration leaves witnessing disabled.

```sh
cargo build --locked -p mdt-tracker --features server --release
export MDT_TRACKER_CONFIG="$PWD/deploy/witness/tracker.toml"
target/release/mdt-tracker check-config
target/release/mdt-tracker serve
```

Use a persistent private data directory and a public HTTPS reverse proxy.
Plain HTTP is limited to IP loopback in MDT clients. Set proxy rate limits
appropriate for the community. A single SQLite writer is sufficient. Each
independent witness needs its own directory, key and clock. Replicas of a
shared tracker must never clone a live witness key or serve different keys
behind the same pinned origin.

- **Community** — Each log has one stable lowercase slug. A submission must
  carry the author's hybrid authorization for this exact post, slug and
  destination key. The same author can submit to multiple communities.
  There is no network crawl and no automatic submission based on tags.
- **Selection** — Set `authors` to an allowlist of full MDT author IDs for a
  members-only log. An empty list allows any author. Remove `required_tag` to
  accept explicitly targeted posts without a topic filter. With both configured,
  both must pass. A tag is a text filter, including in quoted text or code.
  It conveys no membership authority. Revisions qualify separately.
- **Cost** — `only = true` closes general tracker APIs and static web hosting.
  The community directory, witness endpoints, tracker info, health and
  metrics stay available. Leave `content`
  and `media` disabled for the lightest deployment. If general services are
  enabled separately, their custody policy remains independent. Witnessing
  never grants cache permission. The witness sees the signed text and media
  manifest during verification. It retains neither body nor media.
- **Admission** — The tracker-wide `MDT_WRITE_TOKEN` gate also covers witness
  submissions. The witness client never forwards a general tracker token.
  Use the author allowlist for restricted access with the stock client.
- **Capacity** — Monitor `mdt_witness_entries`, `mdt_witness_signed_entries`
  and `mdt_witness_capacity` on `/metrics`. Raise `max_entries` before reaching
  the limit. A full log refuses new IDs and keeps serving prior proofs. It
  never evicts history. Keep the community and interval fixed on restart.

### Checkpoint exchange

After independently checking the keys, configure up to two other operators
in `[[witness.peers]]` as shown in the example. Every ten minutes the tracker
fetches their signed checkpoints, compares its previously saved view against
the new one and relays the latest verified heads. It contacts only configured
origins. No post contents or per-user inventories travel in this exchange.

A conflicting root at the same size, rollback or invalid consistency proof
produces an error on stderr and preserves the prior pin. Investigate conflicts
with the other operators before trusting new timestamps. An outage may also
prevent comparison. This detects inconsistent histories once views meet.
It cannot force isolated witnesses to share their views or correct a dishonest
clock. Monitor clock synchronization. The log refuses an observed clock
rollback past its last stored observation or signature.

### Cost and backups

A local debug test of 1,024 synthetic observations grew the SQLite file from
20,480 to 241,664 bytes, **216 bytes per observation** in that sample including
the tree and indexes. A single proof had 320 raw bytes of sibling hashes and
6,313 bytes of self-contained JSON including the signed checkpoint. With
that root cached, a receipt from the same checkpoint needed **944 bytes**
of JSON, an 85% reduction. A new root requires the full signature again.
These figures exclude HTTP headers, incoming posts and their verification,
operational files and backups. Reproduce the measurement on the intended
host with

```sh
cargo test --locked -p mdt-tracker --features server --lib witness::log::tests::log_cost -- --ignored --nocapture
```

Stop the process before copying the entire private `witness/` directory,
including `witness.key`, `log.sqlite3` and peer heads. Protect that backup.
The post archive and its replay cannot recreate observation times. Never
resume a stale copy that could fork a signed history. Reconcile the last
published checkpoint first. If continuity is lost, use a fresh key and let
readers explicitly establish new trust.

## Publish and verify

Run `mdt witness info https://garden-1.example.org` to discover the advertised
key, scope and limits. Check each key through a separate trusted channel.
Supply a reader-controlled JSON policy in `garden.json`. Replace the example
values before use.

```json
{
  "community": "garden",
  "witnesses": [
    {"origin": "https://garden-1.example.org", "key": "<first verified 64-hex ID>"},
    {"origin": "https://garden-2.example.org", "key": "<second verified 64-hex ID>"},
    {"origin": "https://garden-3.example.org", "key": "<third verified 64-hex ID>"}
  ]
}
```

```sh
mdt post --literal --witness-policy garden.json post.md
# For an existing locally approved public post, or after reconnecting
mdt witness submit POST_ID --policy garden.json
# After the checkpoint window closes
mdt witness check POST_ID --policy garden.json --export receipts.json
mdt witness check POST_ID --policy garden.json --offline
mdt witness verify POST_ID --policy garden.json --proof receipts.json --by UNIX_SECONDS
```

The optional `--witness-policy` also works on `publish` and `revise`. A
malformed policy stops the request before publishing. Once MDT saves a
post, a witness outage cannot undo publication. Inspect the nested
`witness.status`. For `pending`, run `witness check` after a window. For
`failed`, correct the issue and retry `witness submit` with the saved ID.
There is no automatic background resubmission. Offline work gains evidence
only when independent witnesses actually receive it.

Standalone `submit`, `check` or `verify` returns `witnessed` or `insufficient_evidence`.
With `--by`, require `witnessed_by_deadline: true` to count a time-sensitive
entry. The comparison is inclusive. A successful CLI exit only means the
request ran. Check the JSON result before accepting an entry. Existing
feed order and poll tally rules are unchanged.

Keep exported receipts beside the post export. A reader can ingest the post,
supply their own pins and run `verify` offline. A proof file contains no
trusted policy. Each profile also retains verified evidence and trusted
checkpoints under `.mdt/private/witnesses/receipts.sqlite`. Include it in
private backups. Online checks disclose the requested ID to all three origins.
Private imports and withdrawn posts cannot be submitted. A prior signed
observation remains verifiable after withdrawal and does not restore public
availability. The log retains ID, author and time permanently.

## Protocol notes

```mermaid
sequenceDiagram
    participant A as Author
    participant W as Each selected witness
    participant R as Reader
    A->>W: Signed public post and scoped authorization
    W->>W: Verify, store first observation, discard body
    W-->>A: Unsigned acknowledgment
    W->>W: Sign the cumulative root after the window
    R->>W: Request receipt for the exact ID
    W-->>R: Observation, inclusion path and signed checkpoint
    R->>W: Request consistency from last known size
    W-->>R: Consistency path
    R->>R: Check pins, signatures, inclusion, continuity and quorum
```

- `POST /v1/witness` verifies a complete hybrid post and fresh authorization.
  It allows up to five minutes of request age and 60 seconds of forward clock
  skew. Only the server's time after verification enters a new observation.
  Retries preserve the first time even after proof compaction.
- `GET /v1/witness/receipts/{id}` returns a receipt against the latest signed
  root or JSON `null` for an absent or pending entry. A receipt includes
  the author, ID, observed time, zero-based index and sibling path.
  Readers can send their verified root in the `mdt-witness-root` header.
  On an exact match, the response substitutes that root for the full
  `checkpoint` object. Resolve it against the previously verified checkpoint
  for the same witness and community. Always verify the inclusion path and
  keep the full signed checkpoint in portable exports.
- `GET /v1/witness/heads` returns up to three signed checkpoints.
  `GET /v1/witness/consistency/{from}/{to}` returns the hash path for
  two nonempty sizes through the latest signed prefix.
- Use [RFC 9162 §2.1](https://www.rfc-editor.org/rfc/rfc9162.html#section-2.1)
  inclusion and consistency rules. The SHA-256 leaf input is byte zero,
  ASCII `MDT observation v1`, a zero byte, the raw 32-byte post ID, raw
  32-byte author ID and the unsigned 64-bit big-endian time. Internal nodes
  hash byte one followed by left and right digests. The tracker signs only
  changed cumulative roots. Empty windows require no new signatures.
- [Submission and checkpoint statements](../crates/mdt-tracker/src/witness.rs)
  use distinct domain prefixes and JCS arrays. Their SHA-256 digests receive
  MDT hybrid proofs. The checkpoint authenticates the community, witness,
  tree size, root and signing time. A post's proof may be replaced without
  changing its leaf. A revision requires a new ID and new evidence.
