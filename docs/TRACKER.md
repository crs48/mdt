# Public discovery and caching

The tracker stores public MDT signing keys, signed short-lived peer locations, post IDs and provider account bindings. It does not accept phone numbers, email addresses or contact hashes. Enabling discovery is an explicit device setting. Private imports remain private until their author shares them.

```mermaid
sequenceDiagram
    participant App as MDT app / CLI daemon
    participant PDS as Bluesky account PDS
    participant Index as Public tracker
    participant Peer as Friend's peer
    App->>PDS: OAuth-authorized signed MDT identity record
    App->>Index: Request DID → MDT key verification
    Index->>PDS: Read authoritative identity record
    PDS-->>Index: Ownership evidence
    App->>Index: Signed expiring peer location and public post IDs
    App->>Index: Lookup imported public account IDs
    Index-->>App: Verified matches and live peer locations
    App->>Peer: Download signed posts and media
    Note over App,Peer: Verify document signatures and attachment hashes locally
```

## Public addresses

The project tracker and public post viewer live at `https://tracker.mdt.sh`; `https://mdt.sh` hosts the static landing page. New clients migrate the old default `https://mdt.sh` tracker setting automatically while retaining discovery consent, matches, and cache state. Custom tracker URLs are unchanged. Older clients must update their tracker origin. `mdtweet.com` continues to serve the tracker and viewer.

## Community trackers

Use **Your network → Community trackers** to follow public communities on
several trackers from one profile. You can leave **Find your people** paused.
A subscription saves a key locally. It never enables contact matching,
follows authors, sends posts, or changes your timestamp policy. The same
controls are available as [CLI commands](CLI.md#community-trackers).

### Verify the project community

The project operates one community called `mdt` on
[tracker.mdt.sh](https://tracker.mdt.sh/v1/communities). Its initial public
witness key, recorded at the December 15, 2026 launch, is

```text
75b8507aed9af8e5b2e4cc872918c953012e38f50079853f8e8fcef4170d50cd
```

Compare all 64 characters before subscribing. The
[release smoke check](../scripts/check-tracker-smoke.py) also pins this key.
If it changes, pause and check for a rotation announcement from the operator.
The alias `mdtweet.com` reaches the same service and supplies no additional
vote in a timestamp quorum.

### Browse and subscribe

1. Select **Browse trackers**. Keep the configured tracker, choose **Use
   default** for `https://tracker.mdt.sh`, or enter another HTTPS origin.
   **Find communities** contacts just that directory. The directory can
   suggest communities hosted elsewhere.
2. Check the community name, hosting origin and posting rules. Open
   **Review tracker key** and compare the full key with one the community
   shared through a separate trusted channel. A directory can advertise a
   convincing name and a key it controls.
3. Select **Subscribe**. MDT asks the advertised origin to confirm that
   community and key, then saves the subscription in
   `.mdt/private/communities.toml` in this profile. Keep this file private.
4. Use **View posts** or **Refresh** to preview recent public posts. For a
   witness-only tracker, **Check key** verifies the current listing without
   requesting a feed.

MDT checks the saved key, required tag, membership restriction and public
feed setting before refreshing or sharing. If a check fails, confirm the
change independently. To replace a key, use **Manage subscription →
Unsubscribe**, then review the new listing and subscribe again. Unsubscribing
removes the local pin. It cannot retract existing public copies or erase
witness records.

### What a feed verifies

`GET /v1/communities` returns directory hints. On refresh, a content tracker
serves a bounded page from `GET /v1/communities/{community}/posts`. MDT checks
each post's hybrid signature, required tag and inclusion in a checkpoint
signed by the pinned witness for that community. It filters locally blocked
authors and known withdrawals. The preview includes up to 20 posts within
512 KiB, in descending log order. MDT does not import them into your library
or download their attachments.

A valid receipt shows that the selected witness included that exact post ID.
The operator can still omit posts or report an inaccurate time. A pin conveys
no membership privileges and makes no claims about the author's identity or
the truth of a post. For a deadline, use a separately chosen
[three-witness policy](WITNESSES.md#publish-and-verify). MDT requires two
valid observations from distinct pinned witnesses. The author's date,
local first-seen time and archive batch time cannot meet that requirement.

### Share one post

In your feed, open **Details & history** on one of your published posts and
copy its **Post ID**. Under the subscription, open **Share a public post**,
paste the ID and choose **Review post**. Check the text, destination and
public-copy permission before selecting **Send post**. Reviewing stays local.

```mermaid
sequenceDiagram
    participant A as Author
    participant W as Selected witness
    participant C as Public cache on the same tracker
    A->>W: Approved signed post and scoped authorization
    W-->>A: Submission accepted
    opt Tracker hosts a public feed
        A->>C: Post and separate authorization for a public copy
        C-->>A: Cache result
    end
    W->>W: Sign a checkpoint after the observation window
```

Only your own approved public posts qualify. A required tag such as
`#garden` must appear as an exact, case-sensitive word separated by
whitespace. Members-only trackers also check the author against their
allowlist. Neither a matching tag nor a subscription triggers sharing.

The witness receives the signed text and attachment manifest. This action
uploads no media files. On a content tracker it also authorizes **public
access** to the post. Anyone can read a public copy, even if only members
can submit. An accepted post may take a checkpoint window to appear. If
caching fails, the witness may still have recorded the post. Each revision
needs its own submission.

## Device behavior

In **Your network**, enable discovery with a tracker origin. Public Bluesky follows automatically become MDT follows when a verified match appears. Followers and public social profiles in imported contacts produce a **Joined MDT** notice. Notices persist across restarts and can be marked read. Removing an MDT follow is respected on subsequent checks; source imports do not repeatedly add it back.

The daemon checks a bounded batch every minute. Cursors rotate across large graphs, contact profiles and follows. A failed relay announcement does not prevent caching or identity discovery. Private email addresses and phone numbers never enter a lookup request. Their matching is not implemented; see [contact discovery](CONTACT_DISCOVERY.md).

[Bluesky fallback discovery](BLUESKY_DISCOVERY.md) publishes signed, expiring device records independently of the tracker. When the tracker is unavailable, clients can discover known Bluesky connections, use unexpired cached tickets, and request bounded bootstrap pages from AT Protocol relays. The app reports **Bluesky fallback**. Peer transfer remains available; tracker search, web pages and cache access do not. Disable the backup separately in Discovery settings. Existing Bluesky grants need refreshed sign-in to publish the new collection.

Bluesky binds a stable DID to an MDT signing key using a signed record in `sh.mdt.actor.identity`, keyed by the MDT author key. The tracker checks the account's authoritative PDS before accepting it. Claims expire after 30 days; cached ownership checks expire after one day. Clients validate the signed claim and trust the configured tracker to attest that it was found on the PDS. Removing the record takes effect after the binding expires. This is public profile metadata, not a feed post.

X numeric IDs and deterministic alias hashes are supported lookup namespaces. The public X OAuth attestation endpoint is **not implemented yet**, so X sign-in on a device does not currently publish a verified tracker binding. A hash alone never proves account ownership. New `@mentions` continue to use Bluesky exclusively.

## Offline availability

With public caching enabled, the author signs an additional publication authorization before uploading each public document and its attachments. A replica cannot use a copied private document to authorize web publication. The tracker verifies content IDs, author signatures and media hashes. It serves cached posts while the author's app is closed. The public page at `/p/POST_ID` verifies the document signature again in the browser.

Attachment metadata belongs to the post that signed it. If posts disagree about a digest, the tracker bounds transfer by the largest active signed size, verifies the bytes, and requires an active claim with the exact length. Inline responses also require the file header checks and a matching signed MIME type. Other files are served as downloads with `application/octet-stream`. Header checks do not establish that a file is safe to decode.

A signature proves control of the signing key and detects document changes. Imported history is signed as an import; it is not a historical provider signature or a guarantee that a statement is true.

Tracker caching is a public copy. Pausing discovery stops future announcements and uploads; it does not retract cached posts. Global deletion and moderation controls are not implemented in this initial server. Operate it with the documented storage bounds, access monitoring and regular backups.

## Agent commands

```sh
mdt tracker https://tracker.mdt.sh
mdt serve
# In another terminal, or while the desktop app is running:
mdt discover
mdt network-status
mdt lookup bluesky crs.land
mdt bluesky-peers --limit 4
mdt network-query 'Markdown' --limit 20
mdt fetch POST_ID
```

`network-query` performs indexed phrase search over the configured tracker's public cache. It supports `--author`, `--limit` and the JSON `--cursor` returned in `next`. It does not enumerate every peer or all posts on the internet. Search results have locally verified signatures. `fetch` samples up to eight advertised endpoints and balances measured response time with advisory contribution ratios, then falls back to the cache. It can retrieve independent media from different peers and verifies the signed manifest. Its JSON result includes `source`, `peer_selection`, `media_complete` and any `media_pending` failures. See [peer selection and its limits](PEER_SELECTION.md). Retrying resumes missing media. Local `query` and `read` retain their existing private-import opt-in.

## Run a tracker

For Compose, Railway, shared PostgreSQL/S3 and Kubernetes/Pulumi deployments, use the [three-tier hosting guide](HOSTING.md).

```sh
pnpm install --frozen-lockfile
pnpm build:web
cargo run --release -p mdt-tracker --features server
```

Defaults: `127.0.0.1:8787`, `.local/tracker`, `dist-web`. Configure `HOST`, `PORT`, `MDT_TRACKER_DATA`, `MDT_WEB_DIR`. Use HTTPS for remote clients; only explicit numeric loopback origins accept HTTP. The container builds the public frontend and Rust service and runs the service without root privileges. Mount `/data` persistently. Keep one writer replica per SQLite volume. Shared deployments use PostgreSQL and a private S3 archive.

API routes: `/health`, `/ready`, `/metrics`, `/v1/info`, `/v1/announce`, `/v1/accounts/bluesky`, `/v1/lookup`, `/v1/peers/AUTHOR`, `/v1/providers/POST_ID`, `/v1/search`, `/v1/posts/POST_ID`, and `/v1/media/HASH`. Only explicit author publication authorizations can write `/v1/posts`.

Default configurable bounds: 10,000 peers, 1,000,000 provider rows, 16 device keys per provider account, 100,000 cached documents / 512 MiB document JSON, 512 MiB local media, 120 writes per minute for the deployment, four expensive lookups and two concurrent uploads. Search returns at most 50 documents / 512 KiB per page. FTS indexes consume additional disk space. These are prototype operating limits, not measured production capacity.

An extra signed withdrawal for each retained author and root pair can suppress content when the ordinary cache is full. See [hosting and recovery](HOSTING.md) for the reservation rules and how to reconcile interrupted publications.

## Verification

Real loopback HTTP and Iroh tests cover signed discovery, expiry, forged inventory, private-identifier rejection, unauthorized publication, media tampering, paginated search, targeted public-only fetching, automatic following/media sync and restart-safe notices. `node scripts/check-web-signatures.mjs` checks browser verification against a Rust CLI document containing Unicode and rejects altered bodies/signatures. Live PDS OAuth validation and internet relay behavior are separate checks.

## Capacity work and current scale boundary

Registry admission now uses transactional counters rather than scanning complete tables per announcement. Expiry has indexed, bounded reclamation: at most 2,048 provider rows and 128 empty expired peer records per sweep, at most once per minute on announcements, after the existing 24-hour inventory grace period. Expired presence is excluded immediately from lookup results even before reclamation. Backlogs can therefore temporarily consume capacity; a production deployment needs scheduled maintenance and observability. Identity binding reclamation is bounded to 512 expired rows per verified bind.

Repeated inventory announcements only count new rows toward capacity. Migrations initialize counters once from existing data; triggers maintain them thereafter. HTTP database jobs use a 16-slot blocking-work admission queue so SQLite locks and signature checks do not stall Tokio's networking threads. Automatic client ticks are jittered between 45 and 75 seconds.

The 10,000-peer/1,000,000-provider limits and 120-write/minute HTTP protection remain the defaults, configurable through tracker TOML. PostgreSQL replicas share the admission budget. The latter permits only 120 once-per-minute peer heartbeats in isolation; identity/cache writes also consume it. A fast registry benchmark does not override that limit or demonstrate HTTP fleet capacity. Optional bearer-token admission is available. Sharded independent operators, per-client fairness, signed inventory deltas/removals, replica placement and distributed routing remain design work; see [the scale exploration](explorations/0002_[_]_SCALING_MDT_TO_BILLIONS_OF_PEERS.md).

The shared backend has real PostgreSQL/S3 two-replica and recovery tests. It serializes writes on one PostgreSQL primary to preserve capacity and ancestry invariants. Replica count does not imply distributed write scaling. See [hosting recovery and validation limits](HOSTING.md#upgrade-and-validation-status).
