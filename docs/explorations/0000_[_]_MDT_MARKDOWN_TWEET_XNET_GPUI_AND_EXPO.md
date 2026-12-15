# MDT: a fresh, fast peer-to-peer Markdown social app

> Implementation update (2026-11-26): this exploration is the product direction.
> The repository now has an MIT-licensed Rust/Tauri prototype with signed posts,
> local storage, peer exchange, and **media replication**. Attached images, video,
> and files are part of the post, covered by its signature and served by replicas.
> See [the implemented protocol](../PROTOCOL.md) and [current README](../../README.md)
> for exact behavior. Social login, provider import/publishing, hosted discovery,
> and physical-mobile verification remain incomplete.


**Research date:** November 26, 2026 (America/Los_Angeles).

**Status:** research complete; implementation proposed, not started.

**Confirmed product direction:** public posts, readable by everyone, like Twitter;
mobile and desktop applications; Markdown with Mermaid diagrams and LaTeX math;
MDX as a possible later extension; peer-to-peer sharing;
Twitter/X or Bluesky sign-in with automatic import of existing post history;
one composer that can publish to MDT, X, and Bluesky; a fresh implementation with
performance as a primary requirement; portable author signatures; owned domains
`mdt.sh` and `mdtweet.com` for the public app and hosted peer discovery.

## 🎯 Problem and recommendation

MDT should make a short public post something you possess: readable Markdown,
verifiable authorship, stable references, and copies that can travel between people.
Following someone selects a feed and replication policy. It is not a private-room
membership operation.

The first visit should already feel inhabited: sign in with Twitter/X or Bluesky
and watch existing posts populate a dated history. Both providers are initial
product requirements. Import completeness is bounded by what each source exposes.

**Build a fresh, small Rust core and select the clients through measurement.**
Use focused upstream libraries for networking, cryptography, storage, and OAuth.
MDT owns its data model, protocol, storage schema, and client contracts. No xNet
crate, copied application shell, or compatibility requirement is part of the plan.
The xNet observations below are research context, not an extraction backlog.

Tauri desktop/mobile is a useful first experiment for shared Markdown, Mermaid,
and KaTeX rendering. A focused GPUI desktop comparison should measure the same
composer and feed workload before a final shell decision. Expo remains a mobile
candidate if the device experience warrants its native binding work. None is
assumed to be fastest simply because of its language or rendering model.

The first demonstration should prove **offline composition → durable local publish
→ phone/desktop exchange → author disconnects → another peer serves the post**.
The ability to draw a feed is only one part of that demonstration.

## Current repository state and evidence

The MDT directory was empty when this investigation began. This change creates
project documentation only. No framework has been installed or benchmarked.

xNet was inspected locally at
`/Users/crs/Code/xNet`, commit
`b21ab743cd0199d10faef36c6b4b2b75f51518de`, with a clean working tree.
References below pin the inspected source. Code and existing tests were read;
xNet's test suite and native applications were not run for this research.

On November 18, xNet promoted its Rust/Tauri community app and retired the
Electron/TypeScript SDK from the active tree. The remaining local `apps/expo`
generated files are not a maintained mobile application in that tree. Its older
Expo source remains in the legacy tag. [Transition record][x-transition]

### Lessons from current xNet

| Existing implementation | Evidence | Lesson for MDT's new implementation |
| --- | --- | --- |
| Rust library independent of Tauri | `crates/network/Cargo.toml`, `lib.rs` | Keep the new domain core small and independent of its clients. |
| iroh endpoint and peer requests | `peer.rs`, `model.rs` | Evaluate upstream iroh directly; give MDT its own protocol identifier and exchange design. |
| Signed public posts and replies | `model.rs`, `peer.rs::publish_post` | Authorship verification matters; the old plain-text, 280-character model is not MDT's model. |
| SQLite copies and follow subscriptions | `replication.rs` | Signed copies can outlive the author's connection; design and measure new selective replication. |
| Signed versioned profiles and local feeds | `profiles.rs`, `docs/people.md` | Define stale/conflicting profile behavior and paginate local feeds. |
| Storage budgets and moderation | `replication.rs`, `moderation.rs` | Bound storage, bandwidth, and processing per peer. |
| Tauri commands and React UI | `apps/desktop/src-tauri`, `apps/desktop/ui` | Preserve a narrow client/core boundary; choose the UI on its own merits. |

Sources: [network crate][x-crate], [signed models][x-model], [peer implementation][x-peer],
[replication][x-replication], [profiles][x-profiles], [following behavior][x-people],
[moderation][x-moderation], [desktop shell][x-shell].

Four observed constraints inform the new design:

1. **Publication is not offline first.** `publish_post` awaits announcement before
   storing the post in the published queue. MDT should commit the post and outbox
   entry together before attempting network delivery. [Publishing code][x-peer]
2. **Public text has a tracker dependency.** The registry stores signed public
   text, supplies feed cursors, and can reseed posts when peer fetching fails.
   Existing tests explicitly exercise public text surviving the publisher going
   offline. This is useful infrastructure, but it is not serverless operation.
   [Fetch fallback][x-replication], [tracker feeds][x-tracker], [network tests][x-tests]
3. **Follows identify devices.** xNet documents that following an account across
   device replacement and automatic device merging are not implemented. MDT must
   make its author/device distinction explicit. [People][x-people]
4. **Desktop assumptions remain.** The app has desktop-only deep-link configuration,
   window sizing, updater integration, a desktop entry point, and desktop OAuth
   callbacks. Tauri supporting mobile does not mean this app has been ported.
   [Shell][x-shell], [configuration][x-config], [identity][x-identity]

### Useful historical work

The archived [portable social foundations proposal][x-portability] argues for
author-controlled public records, readable exports, replaceable services, and
CRDTs only where simultaneous editing needs them. These are good MDT design
principles; that document identifies itself as a proposal.

The archived [Markdown dialect exploration][x-markdown] identifies a practical
failure: exporting a mention as only `@Alice` loses the stable identity. MDT can
use ordinary Markdown links carrying IDs, such as
`[@Alice](mdt://author/<author-id>)` and `[a post](mdt://post/<post-id>)`.
Use display names as labels, not reference keys.

The archived [Expo demo][x-expo] used Expo SDK 52, SQLite, SecureStore, and the old
`@xnetjs/*` packages. It was described as a developer demo running in Expo Go.
Reuse lessons about navigation and local persistence, not its dependency graph
or an assumption that it contains a working native iroh bridge.

The archived [X importer][x-importer] handles tweets, replies, long-form note tweets,
source IDs, and URL entities. It also handles unrelated private archive buckets;
MDT should import only the requested post/profile data. Its public-bucket labels
must not be treated as proof that an account's tweets were public. Use these as
cases to cover in a fresh importer, not code to transplant.

The current xNet desktop already implements Bluesky OAuth through Jacquard, with
issuer/subject checks, PKCE, DPoP, and ephemeral tokens. Its identity-only flow
does not import historical posts. Implement MDT's provider flow against maintained
OAuth libraries and provider specifications, with its own callbacks and tests.
[xNet identity boundaries][x-identity]

## Social sign-in and automatic history

### First-run experience

Offer **Continue with X** and **Continue with Bluesky**. Open provider authorization
in the system browser, verify the returned account, then begin a resumable history
import automatically. Open the feed as soon as the first batch is available.
Show counts, oldest imported date, missing media, and whether more history remains.
Connecting a second provider should explicitly link it to the existing MDT identity;
matching display names or handles must never merge accounts.

Create MDT signing keys independently of provider access tokens. Store provider
account IDs and Bluesky DIDs as identity links; handles can change. On another
device, provider sign-in alone cannot recover an existing MDT private key. Offer
pairing or backup restoration and define recovery before claiming seamless login
across devices. Local OAuth verification also does not create an offline-verifiable
account-to-key proof for other peers. Keep that trust boundary visible.

### Provider paths and completeness

| Provider | Automatic path after login | Older history / fallback | Honest completeness claim |
| --- | --- | --- | --- |
| Bluesky | Resolve the authenticated DID's PDS; enumerate `app.bsky.feed.post` records | Full repository CAR export; fetch referenced blobs separately | All current post records exposed by that repository snapshot, with media completeness tracked separately |
| X | OAuth user context; paginate authored posts and replies | Paid full-archive search for older public posts; downloaded account ZIP import when unavailable or unsuitable | All accessible records for the completed query/archive, with API and missing-data limits reported |

**Bluesky:** `com.atproto.repo.listRecords` supports collection pagination without
authentication; `com.atproto.sync.getRepo` exports the repository as CAR. Use OAuth
to verify which account is being linked, not because public post reads require a
write permission. Resolve the actual PDS from the DID rather than hardcoding
`bsky.social`. Blobs require separate retrieval. A current repository export is not
a promise to recover deleted posts or every historical edit. Persist pagination
progress and reconcile changes that occur during backfill. [List-records schema][bsky-list],
[repository-export schema][bsky-repo], [export and blob guidance][bsky-export],
[OAuth specification][bsky-oauth]

**X:** use a registered native OAuth 2.0 PKCE client with `tweet.read` and
`users.read`; request `offline.access` when resumable/ongoing authorized sync needs
a refresh token. Do not embed a confidential client secret in shipped apps. X's
user timeline exposes at most 3,200 recent posts. Full-archive search can reach
older public records and is documented for pay-per-use and Enterprise customers.
API access is credit-billed, so background import needs a configured budget and
a visible paused state when credits or access are exhausted. Validate the chosen
endpoint's authentication requirements; any app-only credentials belong in an
appropriate service, not a distributed client. [X OAuth][x-oauth],
[timeline limits][x-timelines], [full-archive search][x-search], [pricing][x-pricing]

The archive fallback requires the user to request and download a ZIP from X; it
cannot be represented as an immediate consequence of OAuth. X says archive
preparation can take days. Keep API-imported history available while waiting, then
merge the archive without duplicates. [X archive download][x-archive]

The product promise should be **automatically bring in all available history and
identify any gaps**, rather than silently declaring the latest API page to be the
whole account. Preserve the ambition to import everything without promising
deleted, inaccessible, or never-exported data.

### Import data and replication

```mermaid
flowchart LR
  Login[Provider login] --> Account[Verified source account]
  Account --> API[Paginated API or repository export]
  ZIP[Optional X archive] --> Parse[Bounded archive parser]
  API --> Normalize[Normalize with source provenance]
  Parse --> Normalize
  Normalize --> Save[Atomic batch and resume checkpoint]
  Save --> History[Local dated history]
  History --> Share[User chooses to share imported history]
  Share --> P2P[Signed MDT import events]
```

Keep `provider`, stable source account ID, source post ID/AT URI, record CID or
revision when available, original timestamp, import timestamp, source URL, reply
and quote targets, raw source record, visibility, and attachment references.
The raw source record lives in local import storage; replicate only intended
public fields. Deduplicate by source identity, not text. Repeated imports and
overlap between API and archive must be idempotent. Do not automatically collapse
similar posts from X and Bluesky into one source record.

Convert source text and entities/facets into Markdown while preserving original
data. Handle Bluesky facet byte offsets correctly for Unicode. An imported reply
may point to a missing parent; retain its source link. A repost is a reference to
someone else's content, not an authored post. Preserve long posts and mark missing
media rather than truncating them to MDT's proposed new-post composer limit.

Historical posts should sort by original date, display their source, and avoid
generating a burst of new-post notifications. An MDT signature proves which MDT
key signed the import; it does not manufacture an original X signature or a
verified Bluesky repository-inclusion proof. Label source evidence accordingly.

Define a distinct `imported_post` event kind whose signature covers its public
source metadata and converted body. Keep the actual import/event creation time
separate from the original source date. Specify a separate bounded import-record
size before freezing the protocol so long historical posts are preserved without
silently bypassing the new-post size limit.

Proposed sharing default: import into local history immediately, with one clear
onboarding choice for redistributing imported public history. Protected X content,
DMs, private account fields, and unrelated ZIP contents must not enter the public
replication pipeline. This sharing default remains a product recommendation;
the user's confirmed requirement is automatic history import.

## Write once, publish to selected platforms

The composer has visible destination controls for **MDT**, **X**, and **Bluesky**.
After accounts are connected and publishing permission is granted, remember the
user's selection. Pressing Post queues all selected destinations without another
confirmation for an ordinary post. Let the user inspect the per-platform text
and attachment previews in the composer and override them where necessary.
Historical imports do not trigger cross-posting.

### Provider capabilities

X publishes through `POST /2/tweets` in user context. Add `tweet.write` when the
user enables X publishing; keep read and refresh permissions for history and
session continuity. The create-post documentation distinguishes ordinary text
limits from Premium accounts, and X uses weighted character counting. Validate
the actual destination payload and supported account capabilities rather than
counting Markdown source characters. API usage remains subject to the configured
credit budget. [Create post][x-create], [OAuth scopes][x-oauth],
[character counting][x-count], [pricing][x-pricing]

Bluesky posts are `app.bsky.feed.post` records created on the account's PDS using
`com.atproto.repo.createRecord`, which returns a URI and CID. Request post-creation
permission when publishing is enabled, such as
`repo:app.bsky.feed.post?action=create`, with the separate blob permissions needed
if image upload is supported. Identity-only login is not authorization to publish.
Use the provider's maintained post schema and rich-text tooling to validate text,
facets, mentions, and embeds. [Create-record schema][bsky-create],
[AT Protocol permissions][bsky-permissions]

### Adapt presentation explicitly

| MDT content | X / Bluesky representation |
| --- | --- |
| Short prose | Readable plain text; native link/mention structures where supported |
| Long Markdown | User-edited short version, explicitly selected thread, or excerpt plus public link |
| Mermaid diagram | Locally rendered image with alt text and an optional source link |
| LaTeX equation | Readable text when suitable, otherwise an image with an accessible description |
| Reply | Platform reply only when a verified parent mapping exists; otherwise show the proposed link/context |

Keep the complete Markdown source on MDT. Render media before queueing its target
payload, preserve the exact preview that was accepted, and show upload/size limits.
Never silently truncate or create a thread. If using an excerpt link, a reachable
HTTPS post viewer must exist; an `mdt://` link alone does not provide a web preview.
Use the owned domains for a public viewer and short links, backed by verified public
copies as described below. Text publishing can ship before that gateway and
automatic diagram-image export, with unsupported transformations clearly requiring
a valid edited external version in the composer.

### Durable, independent delivery

Atomically save the canonical signed document and one durable job per selected
destination/account. Each job stores its operation ID, frozen payload/media hashes,
attempt status, and provider receipt. The local UI returns after that commit;
network requests run independently with bounded concurrency.

```mermaid
flowchart TD
  P[Post with destination selection] --> V[Validate destination previews]
  V --> T[Commit signed document and destination jobs]
  T --> M[MDT peer replication]
  T --> X[X publishing adapter]
  T --> B[Bluesky publishing adapter]
  M --> MS[Peer replication status]
  X --> XS[X post ID or actionable failure]
  B --> BS[Bluesky URI and CID or actionable failure]
```

Use states such as `queued`, `sending`, `published`, `retryable`, `needs_auth`,
`rejected`, and `outcome_unknown`. An X failure must not erase the local document
or undo a successful Bluesky publication. Retry only affected jobs; respect rate
limits and backoff. Store destination IDs so later imports link to the existing
MDT post and never create a publish/import loop. Edits and deletions across
platforms are separate explicit operations with their own outcomes.

Do not promise exactly-once creation across arbitrary provider timeouts. Generate
and persist a Bluesky record key before sending; after an ambiguous response,
fetch that exact record and compare its contents before retrying. X's documented
create endpoint does not establish a client idempotency-key contract: retain an
unknown outcome for reconciliation instead of blindly repeating the request.
An unreconciled job needs a visible user decision before a potentially duplicating
retry. Provider OAuth credentials stay in native secure storage and never enter
Markdown exports, peer replication, or destination receipts.

## Performance as a measured product requirement

Keep typing, scrolling, saving, and reading local. Neither history import,
signature verification, peer catch-up, diagram rendering, nor provider publication
may block the interaction thread. Use pure transforms for document validation and
platform adaptation, with effects handled by bounded workers.

Start with these **provisional engineering targets**, not achieved measurements:

| Path | Initial target | Measurement boundary |
| --- | --- | --- |
| Composer input | p95 input-to-visible-change under 50 ms | Physical device input, including a busy import/sync workload |
| Feed scrolling | p95 application frame work within 16.7 ms for a 60 Hz target | Same mixed-content feed and viewport on each shell |
| Local post save | p95 under 100 ms | Validation/signing plus durable document/outbox transaction; network excluded |
| Cached feed page | p95 under 50 ms for 50 entries | Indexed query and decode from a 100,000-post store; report cold and warm separately |
| Offline cold launch | Interactive cached feed within 1 s desktop / 2 s mobile | Release build on named reference devices; no synchronous provider calls |
| Warm LAN delivery | p95 under 250 ms for a 1 KiB post | Existing connection, signing/validation and durable receipt; no internet latency claim |
| Large local-network catch-up | 10,000 1 KiB posts in under 10 s | Controlled LAN, signatures checked, bounded batches, durable writes; report CPU/peak memory |

Record reference hardware, OS, build revision, dataset seed, compiler settings,
connection state, sample count, and p50/p95/p99. Evaluate text-only and mixed
Markdown/diagram/math workloads. Profile missed targets before adding complexity.
Set memory and battery budgets after the first comparable release-build baseline;
include WebView/native processes and report OS-specific memory/energy metrics.
Do not compare debug Tauri against release GPUI or infer mobile energy from desktop
CPU. These targets can be revised with evidence and an explicit product tradeoff.

Implementation choices to measure:

- Indexed SQLite queries with keyset pagination; never rebuild the whole feed on
  a new post. Batch history imports and peer catch-up without weakening durability.
- Virtualized feed views; cached parsed Markdown and lazy diagram/math rendering.
  Keep large source bodies and media out of routine bridge messages.
- Bounded per-peer streams, frame sizes, queues, inventory pages, and concurrent
  verification. Apply backpressure before decoding unbounded peer input.
- Incremental reconciliation of missing event IDs and resumable cursors; avoid
  broadcasting the entire history on every connection or assuming timestamps prove
  completeness. Signature validation remains mandatory on first acceptance.
- Reuse established connections while active; prioritize interactive work over
  backfill. Suspend background peer work when the OS requires it and avoid rapid
  reconnect loops or continuous provider polling.
- Keep the browser/native boundary at commands and bounded query results, rather
  than copying the entire application state on every UI change.

The fresh core should first prove signed document round-trip, durable local
publication, bounded catch-up, and these measurements in an isolated harness.
Then compare Tauri and GPUI against that same core. Large-framework extraction,
global consensus, a general CRDT database, and speculative custom transport or
cryptography are outside the initial architecture.

## Framework research and tradeoffs

### Tauri 2: desktop and mobile

Tauri supports desktop, iOS, and Android applications with a web UI and Rust
backend. It provides mobile development commands and native plugins in Swift and
Kotlin/Java. A Tauri client is an installed application using a system WebView;
its interface is web-rendered. [Overview][tauri], [mobile development][tauri-dev],
[native mobile plugins][tauri-plugins]

For MDT, this allows the same Rust core and React presentation code on all initial
targets. Rust networking runs in the native backend, so it is not constrained to
the WebView's browser networking APIs. Platform APIs still need appropriate
plugins and permissions.

The requested diagram/math support increases the value of one shared web renderer:
Markdown parsing, Mermaid, and KaTeX can run in both Tauri clients. Bundle the
renderers and fonts for offline reading. This is an integration advantage to test,
not a claim that mobile performance is already established.

Validate mobile text selection, composition/IME, keyboard avoidance, navigation,
safe areas, accessibility, share-in/share-out, deep links, and suspend/resume on
physical devices. Audit each required plugin's mobile support. Keep desktop-only
updater and window integrations behind platform-specific adapters. OS background
restrictions remain regardless of the UI framework.

**Assessment:** a useful first experiment for one shared renderer and a compact
project. Its performance and mobile UX must earn adoption in real measurements.

### GPUI: a distinct desktop option

GPUI provides a Rust UI rendered by the GPU on macOS, Windows, and Linux. It draws
its own controls; it does not embed a browser or use platform widgets. Its view
construction is declarative, while state lives in GPUI entities. The upstream
README warns that it remains pre-1.0 with breaking changes. [GPUI examples][gpui-examples],
[upstream README][gpui-readme]

That is attractive for a Rust-heavy, keyboard-friendly Markdown desktop app.
It does introduce a second presentation implementation if mobile uses Tauri or
Expo. Markdown editing, selection, accessibility, and large feeds need their own
evaluation; Zed's existence does not establish that an MDT editor is turnkey.
The former GPUI Component project now points to [GPUI Kit][gpui-kit], a candidate
component library to evaluate and pin with a compatible GPUI version.

**Assessment:** worthwhile if the desktop interaction quality justifies a separate
UI. Prototype a composer and feed before choosing it as the primary shell.

### Expo / React Native: a distinct mobile option

Expo supports custom native code through development builds and local Expo
modules. Expo Go only includes its bundled native modules, so an MDT Rust/iroh
module requires a custom build. [Expo native code][expo-native]

A viable proposed bridge is:

```text
React Native UI → local Expo module → Swift/Kotlin → UniFFI → mdt-core (Rust)
```

UniFFI generates Swift and Kotlin bindings for Rust interfaces; native library
compilation and packaging remain our responsibility. iroh also maintains Swift
and Kotlin bindings. Its Node.js package is not evidence of React Native support,
and transport bindings alone do not expose MDT storage and protocol behavior.
[UniFFI][uniffi], [iroh bindings][iroh-ffi]

**Assessment:** a good option when native mobile controls and the React Native
ecosystem matter more than sharing the Tauri UI. It adds build and binding work
compared with Tauri mobile for this particular Rust-based project.

| Combination | UI sharing | Rust integration | Reason to choose |
| --- | --- | --- | --- |
| **Tauri desktop + Tauri mobile** | React components and client contract across targets | Tauri commands to shared core | First experiment for shared Markdown, diagram, and math rendering |
| **GPUI desktop + Tauri mobile** | Domain types and behavior; separate presentation | Rust desktop calls; Tauri mobile commands | Specialized desktop while keeping mobile Rust integration simple |
| **GPUI desktop + Expo mobile** | Domain types and behavior; separate presentation | Rust desktop calls; mobile native bindings | Specialized desktop and React Native mobile controls |
| **Tauri desktop + Expo mobile** | Some TypeScript logic; DOM and native UI remain different | Tauri commands plus mobile bindings | Web-rendered desktop with a separate native mobile UI |

No speed, memory, battery, or binary-size ranking was measured in this research.
Do not treat “native” as one rendering model: GPUI draws controls, Expo uses React
Native, and Tauri uses a WebView inside a native application.

## Public P2P architecture

### Keep the core independent of the UI

```mermaid
flowchart TB
  T[Tauri desktop and mobile UI] --> TC[Tauri command adapter]
  G[Optional GPUI desktop] --> C[Shared Rust core]
  E[Optional Expo mobile] --> EM[Expo module and UniFFI]
  TC --> C
  EM --> C
  C --> D[Pure document and event rules]
  C --> DB[SQLite records, feed index, outbox]
  C --> K[Platform key storage adapter]
  C --> Import[Provider login and resumable import adapters]
  Import --> Sources[X API or archive and Bluesky PDS]
  C --> Outbox[Durable per-destination publishing jobs]
  Outbox --> Publish[X and Bluesky publishing adapters]
  C --> N[iroh networking]
  N <-->|signed public records| P[Other devices]
  N <-->|signed public records| S[Persistent seed peer]
  N -. connection fallback .-> R[Transport relay]
  C -. optional discovery .-> I[Replaceable public index]
```

Prefer pure validation and projection functions, typed commands, immutable event
values, and small adapters for networking, clocks, key storage, and persistence.
Let one Rust storage owner transact over the database. UIs should request bounded
pages and receive change notifications, not open a second independently managed
SQLite connection or load every post into memory.

### Separate routing, retention, and discovery

iroh provides authenticated encrypted connections and relay fallback. It does not
define MDT's document format, retention promises, or social feed. Its connection
encryption does not make a publicly replicated post private. [iroh overview][iroh]

| Role | Purpose | Limitation |
| --- | --- | --- |
| Transport relay | Help peers connect; forward live encrypted traffic when needed | Does not by itself retain posts for offline readers |
| Seed/replica peer | Retain and serve signed public documents | Availability depends on retention policy and uptime |
| Discovery index | Find authors, posts, and providers | Its results are a partial view of the network |
| Local database | Read offline, preserve drafts/outbox, build a feed | Losing the only copy loses the content |

One operator can host several roles, but their contracts should stay distinct.
Start with configurable bootstrap/seed peers and direct profile links. Test
operation with a seed replaced. An “Everyone” feed should mean posts known to
the selected indexes, not a claim to enumerate the entire P2P network.

### Owned domains and the initial hosted tracker

The user owns `mdt.sh` and `mdtweet.com`. Use them to make joining, sharing, and
finding content straightforward. The proposed allocation below has not been
deployed and does not imply DNS, credentials, or hosting were inspected.

| Surface | Proposed address | Responsibility |
| --- | --- | --- |
| Public website | `https://mdtweet.com` | Product explanation, downloads, profiles, documentation links |
| Public post viewer | `https://mdtweet.com/p/<event-id>` | Read a verified public Markdown post, its source, and signature status |
| Short link | `https://mdt.sh/p/<event-id>` | Redirect/open the same immutable post identity; app links where supported |
| Provider tracker | `https://tracker.mdt.sh` | Resolve event IDs to recent peer advertisements |
| Persistent seed | Service endpoint chosen during deployment | Retain configured public records and serve them as a peer |

The tracker maintains a bounded index of:

```text
event ID → provider endpoint public key, reachable address/relay hints,
           advertisement version, expiration, last observed status
```

Providers sign their own advertisements with the endpoint key. Bind each signature
to the event ID, endpoint, expiry, and tracker/protocol context; enforce replay,
size, request-rate, and per-provider inventory limits. The tracker verifies the
advertiser's control of that key. It does not infer the advertiser authored the
post, and a signed advertisement is still only a claim to hold a reachable copy.

Use batched inventory deltas and expiring leases. A starting experiment can use
five-minute leases with jittered renewal while a peer is active; tune from observed
load and energy. A suspended phone's lease expires naturally. Do not require a
background heartbeat to make cached content readable or to retain author identity.

Readers query by event ID, try a small number of candidate providers with bounded
timeouts, and verify the document ID, signature, and author authorization after
fetching. Invalid or stale advertisements cannot create authentic posts. A tracker
can omit providers, observe requests, or go offline, so cached routes, direct peer
links, and configurable alternate trackers remain useful. “Known providers” is
not a guarantee of complete coverage, possession, availability, or popularity.

```mermaid
sequenceDiagram
  participant P as Provider peer
  participant T as tracker.mdt.sh
  participant R as Reader peer
  participant W as Public web gateway
  participant S as Persistent seed
  P->>T: Signed, expiring offer for event ID
  R->>T: Find candidate providers
  T-->>R: Bounded provider list
  R->>P: Fetch over peer transport
  P-->>R: Signed Markdown file
  R->>R: Verify ID, signature, and author authority
  W->>S: Retrieve available public copy
  S-->>W: Signed Markdown file
  W->>W: Verify and render public post page
```

For reliable public links, arrange retention on a seed before claiming a post is
available through the hosted viewer. The gateway can cache verified public files
and serve a raw `.md` download. If the content is missing, show unavailability;
the tracker alone cannot supply its body. Keep the user's local publication and
peer sharing independent of gateway retention success.

Initially these services may share a deployment for simplicity. Keep the tracker
API, replica storage, and web rendering behind separate modules so either can be
replaced or operated elsewhere. Domains are discovery and distribution addresses;
neither domain ownership nor a TLS certificate is the author's signing identity.
Public indexes and gateways apply their own content/retention policies without
rewriting signed documents. A transport relay is an additional networking role,
not a substitute for any of these three services.

### Mobile availability

Phones are intermittent peers. Expo's documented background scheduling is
deferrable and controlled by iOS/Android, rather than a continuous worker. Choosing
Tauri does not remove those operating-system constraints. Design foreground sync,
resumable catch-up, and explicit last-sync state first. [Background task behavior][expo-background]

```mermaid
sequenceDiagram
  participant A as Author phone
  participant L as Local database
  participant S as Seed or friend's desktop
  participant B as Reader phone
  A->>L: Atomically save signed post and outbox entry
  L-->>A: Saved locally; sharing pending
  A->>S: Send public post when connected
  S->>S: Verify and durably store
  S-->>A: Acknowledge accepted copy
  A->>L: Record replication acknowledgement
  Note over A: Author goes offline
  B->>S: Request missing posts with a bounded cursor
  S-->>B: Signed copies
  B->>B: Verify, deduplicate, save, render Markdown
```

A transport send is not a storage receipt, and a receipt is not a guarantee of
permanent retention. If no copy is reachable, report unavailability. Push delivery
is a later platform integration, not proof that a P2P socket can stay alive.

## Portable signed Markdown

### What a signature establishes

Each author has a private signing key and a corresponding public verification key.
Publishing signs the document with the private key. Anyone receiving the file can
check its contents against the public key without consulting MDT infrastructure.
Propose Ed25519 through an established implementation, with the standard's test
vectors, rather than implementing cryptography ourselves. [Ed25519 / RFC 8032][eddsa]

A signature proves that the matching private key signed the covered content and
that it has not changed. It does **not** establish factual truth, a legal identity,
the actual creation time, or that a key was never compromised. The UI should say
“Valid signature” and separately describe the evidence linking that key to a person
or external account. Never show a factual-veracity badge based on a signature.

```mermaid
flowchart LR
  D[Markdown and semantic metadata] --> C[Canonical payload]
  K[Author private key] --> S[Sign locally]
  C --> S
  S --> F[Portable Markdown with signature and public key]
  F --> V[Offline verification]
  V --> A[Signature valid for this key]
  V --> R[Changed, malformed, or invalid]
  A --> I[Evaluate identity-link evidence separately]
```

### One readable file carries its proof

Use a `.md` file with a small versioned signing header. The ordinary Markdown body
remains readable, and the header carries the public key, signature, and metadata
needed to verify it. This supersedes the earlier sidecar-required proposal: moving
one signed post file should not lose its proof.

Illustrative format; key values below are placeholders, not valid signatures:

```markdown
---
format: "mdt.event.v1"
kind: "post"
body_format: "mdt.markdown.v1"
author: "ed25519:<author-public-key>"
signer: "ed25519:<author-public-key>"
authorization: null
created_at: 1795737600
nonce: "<random-id>"
reply_to: null
assets: []
event_id: "sha256:<canonical-payload-hash>"
signature: "ed25519:<signature>"
---
Small thought: **a post can be a document you own**.

Following up on [Alice's idea](mdt://post/<event-id>).
```

Define the header grammar strictly before publishing a protocol: bounded sizes,
known fields, fixed types, no duplicate keys or YAML executable/custom tags,
aliases, or implicit date coercion. Unknown protocol versions fail verification
instead of falling back to a misleading “valid” badge. Unsigned plain Markdown
can be read or imported as a draft, clearly distinguished from signed documents.

Proposed signing procedure:

1. Parse the header into the versioned typed payload, excluding derived `event_id`
   and `signature`, and attach the exact UTF-8 Markdown body as `body_markdown`.
2. Canonicalize that payload with JSON Canonicalization Scheme and prepend an
   MDT-specific protocol/version domain separator. Constrain numeric fields to
   the protocol's safe integer range and disallow floating-point fields in v1.
3. Compute the event ID from SHA-256 of those bytes; sign those same bytes with
   Ed25519. Verification recomputes both and checks the signer is authorized for
   the claimed author, rather than trusting an `author` string.
4. Preserve the body exactly, including newline and Unicode sequences. Header
   key ordering may vary without changing the canonical typed payload. Specify
   the exact header/body separator and final-newline behavior in test vectors.

Canonicalization makes the signed data independent of header formatting; it must
not silently change the authored body. [JCS / RFC 8785][jcs]

Cover reply/revision targets, source provenance for imports, body-format version,
and attachment content hashes in the signed payload. A signature over a remote
URL alone cannot authenticate whatever that URL serves later. Mermaid/LaTeX source
is signed; locally derived diagrams and equation renderings are rebuildable views.

An export directory can contain `posts/<event-id>.md`, optional content-addressed
assets, and a completeness manifest. A single text-only file remains independently
verifiable. Editing the body invalidates the old signature; an explicit new
publication or revision receives a new signature and event ID.

### Connect keys to people without confusing the trust boundaries

Friends can compare key fingerprints or scan a profile QR. Provider links use
stable account IDs and evidence of control, not names or matching avatars. OAuth
success establishes a link locally for that client; it is not automatically a
portable proof that every other peer can verify.

Expose separate evidence levels: valid document signature, recognized/pinned
author key, locally confirmed account link, and independently checked public
account proof. A Bluesky proof may eventually include a signed repository commit
and record-inclusion chain bound to the account's DID; fetching a record from a
PDS alone is a different trust level. X account-link evidence may depend on live
provider checks or an explicitly trusted attestation service. Do not present those
as interchangeable offline guarantees. [AT Protocol repository proofs][bsky-proof]

Imported historical posts carry a signed **import claim** with source identifiers
and dates. The new MDT signature does not prove that the source post originally
existed at that date. Preserve genuine source evidence where available and label
its verification status. Cross-post receipts likewise identify destination records;
they do not turn X or Bluesky into the signing authority for the original MDT file.

For the first crypto fixture, `author == signer`. Before a usable phone-plus-desktop
release, support explicit device enrollment under a stable author identity, with
root-signed device certificates, scoped permissions, and a defined revocation and
recovery model. Include the required delegation proof with a portable file. Keep
social signing authority distinct from ephemeral transport identity. Revocation
freshness cannot be guaranteed offline; cached state needs an as-of indicator.
An author-supplied timestamp alone cannot prove a post predates key compromise.

Use native key-storage adapters and keep signing secrets out of the UI API. Device
loss needs pairing, encrypted backup, or another explicit recovery mechanism;
logging into X/Bluesky does not recreate a lost MDT private key. Protected storage
is not recovery. Expo documents Keychain on iOS and Keystore-backed encrypted
storage on Android, not a universal Secure Enclave signing guarantee.
[SecureStore][securestore]

Start with immutable posts and replies. Add author-signed deletion requests before
inviting public users; these affect cooperating replicas, not copies held by others.
Edits can later create signed revisions referring to the original post. Preserve
revision conflicts instead of silently overwriting simultaneous edits. A CRDT is
unnecessary for independently authored posts.

### Initial dialect: Markdown, Mermaid, and math

Keep the body as Markdown text and version the supported dialect in the signed
`body_format` field. Start with a CommonMark-style baseline and these explicit
extensions; Mermaid and math are not part of core CommonMark.

| Content | Source syntax | Initial behavior |
| --- | --- | --- |
| Prose and code | Headings, paragraphs, emphasis, lists, quotations, links, fenced code | Render consistently on desktop and mobile |
| Diagrams | Fenced blocks tagged `mermaid` | Render locally; retain a source view and useful error state |
| Inline math | `$a^2 + b^2 = c^2$` | Render LaTeX-style math with KaTeX |
| Display math | `$$` delimiters on separate lines | Render a display equation with narrow-screen overflow handling |
| Unknown fenced blocks | A language tag the client does not recognize | Show readable code; preserve the original bytes |
| MDX | JSX, JavaScript expressions, imports | Future format; not evaluated by the initial renderer |

Example portable post:

````markdown
## A small network

For $n$ peers, a fully connected graph has:

$$
E = \frac{n(n-1)}{2}
$$

```mermaid
flowchart LR
  Alice <--> Bob
  Bob <--> Carol
```
````

Treat LaTeX support as math typesetting, not a full TeX document compiler. Specify
escaping for literal dollars and do not parse math inside inline/fenced code.
Import adapters should preserve literal source text: a tweet mentioning `$5` or
containing backticks must not unexpectedly acquire mathematical or code semantics.
Use escaping where needed while retaining the original provider record.

For the Tauri experiment, use a shared Markdown syntax tree with a small renderer
registry for diagram and math nodes. Cache output by source hash, renderer version,
and presentation settings; render only visible or expanded diagrams in long feeds.
The source text is authoritative. Derived SVG/HTML is a local cache, never the
signed document. Old clients can show source without changing post identity.

Keep Mermaid in `securityLevel: "strict"`, enforce text/graph bounds, and prevent
document directives from overriding application policy. Mermaid documents strict
mode as encoding HTML labels and disabling click functionality. Use KaTeX with
`trust: false`, finite size/expansion limits, per-document macro state, and error
fallbacks. Preserve accessible source descriptions and test math accessibility.
[Mermaid configuration][mermaid-config], [KaTeX options][katex-options]

Initially exclude embedded HTML, executable components, arbitrary remote embeds,
and automatic external-image fetching. Bound input size and parser depth and
allowlist link schemes. Additional embeds can join the renderer registry later
with a versioned syntax and plain-text fallback.

GPUI would need a separate diagram/math rendering strategy, such as a constrained
local renderer producing supported image artifacts plus accessible source. Expo
would need native renderers or a dedicated WebView for these blocks. Neither route
was prototyped here; include equation and diagram fidelity in any client comparison.

### Longer-term MDX

MDX adds JSX, JavaScript expressions, and imports/exports to Markdown. Treat it as
a separate explicit format with a component and execution model, not a switch
that evaluates old public posts as code. A curated component vocabulary could be
an intermediate step, but full MDX would need an isolated runtime without native
bridge access and a readable fallback for other clients. The initial `.md` format
should remain valid independently of that future experiment. [MDX format][mdx]

Recommend a short composer with collapsed long posts rather than inheriting xNet's
280-character protocol limit. An initial 16 KiB body ceiling is a proposed resource
bound to test, not a settled product limit.

## Adjacent protocol: Nostr

Nostr already specifies signed events, public keys, content identifiers, and
WebSocket relay subscriptions. Its NIP-23 defines Markdown articles. This makes it
a serious alternative if joining an existing public ecosystem matters more than
direct device-to-device transport. [NIP-01][nostr-1], [NIP-23][nostr-23]

It is not an exact fit without decisions: NIP-10 short notes discourage Markdown,
and NIP-23 support is not expected of every short-note client. Standard Nostr relay
delivery also differs from the requested peer transport. Sending Nostr events over
iroh would require an additional transport agreement. [NIP-10][nostr-10]

Recommendation: borrow established signed-event concepts and explicitly revisit
Nostr compatibility before freezing MDT's protocol. For this first experiment,
evaluate upstream iroh directly and prove Markdown round-trip. Do not promise compatibility
by putting Markdown into an arbitrary short-note event.

## Implementation checklist

Later identity refinement: Bluesky remains canonical; imported X mentions use
versioned hashed legacy aliases. See [IDENTITY.md](../IDENTITY.md) for implemented
local resolution and remaining portable ownership-proof/discovery work.

### Research completed in this change

- [x] Inspect active xNet networking, post models, profiles, replication, and shell.
- [x] Inspect archived Expo and Markdown/social portability work.
- [x] Confirm public readership and include Tauri mobile in the comparison.
- [x] Research current primary documentation for GPUI, Expo, Tauri, iroh, and Nostr.
- [x] Research X/Bluesky sign-in, historical API limits, and archive/repository import paths.
- [x] Specify initial Markdown, Mermaid, and math scope, with MDX reserved for later exploration.
- [x] Replace extraction/reuse tasks with a fresh implementation and provisional performance targets.
- [x] Research X and Bluesky publication and define independent destination delivery.
- [x] Define portable file signatures, identity evidence, and the owned-domain tracker/gateway roles.
- [x] Record a recommendation, protocol boundaries, and staged validation work.

### Gate 0: prove account and history import

Implementation is present in the shared Rust service, desktop app, and CLI.
Live provider consent/refresh and real account history remain unverified; see
[SOCIAL.md](../SOCIAL.md). Gate 0 is not yet a completed release gate.

- [x] Implement MDT Bluesky OAuth using a maintained library and native callbacks; verify stable account IDs.
- [x] Require a verified Bluesky account and a signed [MDT identity proof for circles](../PROTOCOL.md#public-posts-addressed-to-circles) in the desktop app and local API.
- [ ] Register/configure the X native OAuth client and select a budgeted history-access path.
- [x] Implement automatic resumable Bluesky post backfill from the resolved PDS.
- [x] Implement automatic X timeline import and full-archive backfill where access permits.
- [x] Implement a focused X archive parser as the missing-history fallback, without executing archive JavaScript.
- [x] Preserve provenance, dates, threads, long posts, and attachment references; deduplicate overlapping imports.
- [x] Show partial/paused/completed import states and let users continue using the app during import.

### Gate 1: prove the mobile and transport boundary

- [x] Add an MIT license, contributor instructions, and CI definitions.
- [x] Sign attachment descriptors and transfer image/video/file bytes by content hash.
- [x] Verify received media before serving it; replicate media with the author offline.
- [x] Record an initial reproducible release-core benchmark on this Mac.
- [ ] Verify rich-media behavior and picker/lifecycle support on physical phones.

- [x] Establish reference hardware, reproducible datasets, and a release-build performance harness.
- [x] Create `crates/mdt-core` and a small Tauri React client with desktop/mobile entry points.
- [x] Define the experiment's event format, separate MDT protocol ID, and bounded peer exchange.
- [x] Specify canonical signed bytes, embedded proof format, key encoding, and independent signature test vectors.
- [x] Save a draft, atomically publish to local storage/outbox, and restart without data loss.
- [ ] Exchange and verify a post between desktop and a physical phone.
- [x] Let a second peer serve that post after the original author closes the app.
- [ ] Suspend/resume the phone and switch Wi-Fi/cellular with recoverable sync state.
- [ ] Test keyboard, selection, IME, safe areas, navigation, and screen-reader use.
- [ ] Render a post containing prose, code, a Mermaid diagram, and inline/display math on both clients offline.
- [ ] Decide whether Tauri meets the mobile requirements; record evidence before adopting it.

### Gate 2: measure and choose clients

- [x] Compare Native Shell 0.7.1 and Tauri with matched macOS release fixtures; retain Tauri for now ([results](../UI_FRAMEWORK_COMPARISON.md)).

- [ ] Compare a focused GPUI composer/feed experiment against Tauri using the same core and datasets.
- [ ] Test Expo native bindings if Tauri mobile fails a specific required workflow.
- [ ] Pin compatible dependency versions and record per-platform runtime verification.

### Gate 3: publish across platforms

- [ ] Add destination controls, remembered selections, write-permission onboarding, and platform previews.
- [ ] Save the signed post and per-account publication jobs in one transaction.
- [ ] Implement X create-post and Bluesky create-record adapters with stored receipts and bounded retries.
- [ ] Reconcile ambiguous provider outcomes and prevent duplicate imports or re-export loops.
- [ ] Validate destination text/media limits and implement explicit rich-content fallbacks.
- [ ] Exercise one-provider failure, token expiry, offline queueing, and restart during delivery.

### Gate 4: make the public MVP usable

- [ ] Implement stable authors, explicit device enrollment, revocation, and recovery.
- [ ] Add profiles, follow/unfollow, chronological feed, replies, and profile QR links.
- [ ] Add byte-preserving Markdown export/import with verification and completeness reporting.
- [ ] Add author deletion requests, local mute/block, input limits, and bounded retention.
- [ ] Support configurable seed/index services and understandable availability states.
- [ ] Build and verify installable apps on each supported OS before claiming support.

### Gate 5: provide public links and peer discovery

- [ ] Choose hosting and configure the proposed domain/service layout when implementation is ready.
- [ ] Implement signed expiring provider advertisements, bounded queries, and batched inventory updates.
- [ ] Add a persistent seed and verified read-only public viewer with raw Markdown download.
- [ ] Resolve `mdt.sh` share links to `mdtweet.com` post pages and native app links.
- [ ] Keep local publication, direct peers, and offline file verification functional when the tracker/gateway fails.

## Validation checklist

These are future implementation checks. None has been run against an MDT app.

- [ ] Modified body, author, reply target, or signature is rejected.
- [x] Verify a copied single `.md` offline, with no sidecar, tracker, or account-provider access.
- [ ] Reject duplicate/ambiguous header keys and unauthorized signers; preserve signature validity across allowed header formatting changes.
- [ ] Distinguish valid signatures, pinned keys, account-link evidence, revoked/stale authorization, and unsigned imports.
- [ ] Verify attachment hashes and imported-source claims without overstating original authorship evidence.
- [ ] Duplicate delivery is idempotent; a crash between saving and sending preserves the outbox.
- [ ] Invalid signatures, oversized frames, malformed Markdown, and harmful URI schemes fail safely.
- [ ] Export/import preserves bytes, IDs, signatures, references, and the declared export scope.
- [ ] An author outage still permits reads from a replica; loss of all providers shows unavailable.
- [ ] Direct traffic and relay fallback are exercised separately across actual network boundaries.
- [ ] A configured seed/index can be replaced without changing author or post identities.
- [ ] No slow peer stalls the UI; feed pagination and storage/bandwidth limits remain bounded.
- [ ] Multi-device authorization and recovery are verified independently of transport identity.
- [ ] Foreground, suspended, force-quit, restarted, and offline mobile behavior is recorded honestly.
- [ ] OAuth cancellation, callback replay, account mismatch, token expiry, and native redirects are tested.
- [ ] An X history exceeding 3,200 posts is backfilled or explicitly labeled incomplete.
- [ ] Bluesky pagination/repository export includes old posts and records gaps in media retrieval.
- [ ] Repeating API/archive imports or resuming after a crash produces no duplicate history entries.
- [ ] Source timestamps, Unicode facets, long posts, replies, and quotes survive Markdown conversion.
- [ ] Protected posts and unrelated private archive buckets never become public replication records.
- [ ] Mermaid and math source survive export/import exactly; unsupported syntax remains readable.
- [ ] Malformed diagrams/equations fail per block without breaking the feed or changing signed text.
- [ ] Large diagrams and recursive math macros stay within limits; document settings cannot relax renderer policy.
- [ ] Literal currency, escaped dollars, and code fences do not accidentally become math during import/rendering.
- [ ] Diagram and equation layout, source fallback, accessibility, and offline fonts work on physical phones.
- [ ] Publish one post to all three destinations and show independent receipts/statuses.
- [ ] Provider failure or ambiguous timeout never repeats a successful destination or silently creates duplicates.
- [ ] Imported copies of cross-posted records link back to their canonical MDT post without republishing.
- [ ] Destination previews preserve intent for long text, mentions, links, equations, and diagrams.
- [ ] Record latency, catch-up, memory, and energy baselines under mixed foreground/background load.
- [ ] Verify resource bounds and responsiveness with a slow peer, large history, and malformed input.
- [ ] Expired/replayed advertisements and forged provider keys cannot create trusted provider state.
- [ ] A dishonest provider's altered document is rejected even when returned by the configured tracker.
- [ ] A public short link remains readable from a seed after the author goes offline; missing copies show unavailable.
- [ ] Tracker shutdown affects discovery without invalidating signatures or existing direct routes.

## Next action

The signed-document core, local publication record, attachment replication, and
initial performance harness now exist. Connect them to the phone-to-desktop experiment.
Add provider login/history and the independent publishing adapters against their
actual access configuration. Compare clients on measured workloads, keeping the
domain crate independent so the UI choice does not force a new network protocol.

## References

Local observations above come from the pinned xNet commit and archived Git objects.
External sources are primary project documentation, consulted November 26, 2026.
Framework support is documentation evidence; platform suitability remains untested.

[x-transition]: https://github.com/crs48/xNet/blob/b21ab743cd0199d10faef36c6b4b2b75f51518de/LEGACY.md
[x-crate]: https://github.com/crs48/xNet/blob/b21ab743cd0199d10faef36c6b4b2b75f51518de/crates/network/Cargo.toml
[x-model]: https://github.com/crs48/xNet/blob/b21ab743cd0199d10faef36c6b4b2b75f51518de/crates/network/src/model.rs
[x-peer]: https://github.com/crs48/xNet/blob/b21ab743cd0199d10faef36c6b4b2b75f51518de/crates/network/src/peer.rs
[x-replication]: https://github.com/crs48/xNet/blob/b21ab743cd0199d10faef36c6b4b2b75f51518de/crates/network/src/replication.rs
[x-profiles]: https://github.com/crs48/xNet/blob/b21ab743cd0199d10faef36c6b4b2b75f51518de/crates/network/src/profiles.rs
[x-people]: https://github.com/crs48/xNet/blob/b21ab743cd0199d10faef36c6b4b2b75f51518de/docs/people.md
[x-moderation]: https://github.com/crs48/xNet/blob/b21ab743cd0199d10faef36c6b4b2b75f51518de/crates/network/src/moderation.rs
[x-tracker]: https://github.com/crs48/xNet/blob/b21ab743cd0199d10faef36c6b4b2b75f51518de/crates/network/src/post_tracker.rs
[x-tests]: https://github.com/crs48/xNet/blob/b21ab743cd0199d10faef36c6b4b2b75f51518de/crates/network/tests/network_flow.rs
[x-shell]: https://github.com/crs48/xNet/blob/b21ab743cd0199d10faef36c6b4b2b75f51518de/apps/desktop/src-tauri/src/main.rs
[x-config]: https://github.com/crs48/xNet/blob/b21ab743cd0199d10faef36c6b4b2b75f51518de/apps/desktop/src-tauri/tauri.conf.json
[x-identity]: https://github.com/crs48/xNet/blob/b21ab743cd0199d10faef36c6b4b2b75f51518de/docs/identity.md
[x-portability]: https://github.com/crs48/xNet/blob/b57516c781dd089cf9568784b98d33f4b159dfe9/docs/explorations/0496_%5B_%5D_PORTABLE_SOCIAL_FOUNDATIONS.md
[x-markdown]: https://github.com/crs48/xNet/blob/b57516c781dd089cf9568784b98d33f4b159dfe9/docs/explorations/0448_%5B_%5D_ONE_MARKDOWN_DIALECT_ID_BEARING_MENTIONS_AND_DEEP_LINKS_FOR_EVERY_NODE.md
[x-expo]: https://github.com/crs48/xNet/blob/legacy-sdk-2026-11-18/apps/expo/README.md
[x-importer]: https://github.com/crs48/xNet/blob/legacy-sdk-2026-11-18/packages/social/src/importers/x.ts
[x-oauth]: https://docs.x.com/fundamentals/authentication/oauth-2-0/authorization-code
[x-timelines]: https://docs.x.com/x-api/posts/timelines/introduction
[x-search]: https://docs.x.com/x-api/posts/search/introduction
[x-pricing]: https://docs.x.com/x-api/getting-started/pricing
[x-create]: https://docs.x.com/x-api/posts/create-post
[x-count]: https://docs.x.com/fundamentals/counting-characters
[x-archive]: https://help.x.com/en/managing-your-account/how-to-download-your-x-archive
[bsky-list]: https://github.com/bluesky-social/atproto/blob/main/lexicons/com/atproto/repo/listRecords.json
[bsky-repo]: https://github.com/bluesky-social/atproto/blob/main/lexicons/com/atproto/sync/getRepo.json
[bsky-export]: https://atproto.com/blog/repo-export
[bsky-oauth]: https://atproto.com/specs/oauth
[bsky-create]: https://github.com/bluesky-social/atproto/blob/main/lexicons/com/atproto/repo/createRecord.json
[bsky-permissions]: https://atproto.com/specs/permission
[bsky-proof]: https://atproto.com/specs/repository
[eddsa]: https://www.rfc-editor.org/rfc/rfc8032
[jcs]: https://www.rfc-editor.org/rfc/rfc8785
[tauri]: https://v2.tauri.app/start/
[tauri-dev]: https://v2.tauri.app/develop/
[tauri-plugins]: https://v2.tauri.app/develop/plugins/develop-mobile/
[gpui-examples]: https://gpui.rs/examples/
[gpui-readme]: https://github.com/zed-industries/zed/blob/main/crates/gpui/README.md
[gpui-kit]: https://gpui-kit.com/
[expo-native]: https://docs.expo.dev/workflow/customizing/
[expo-background]: https://docs.expo.dev/versions/latest/sdk/background-task/
[securestore]: https://docs.expo.dev/versions/latest/sdk/securestore/
[uniffi]: https://mozilla.github.io/uniffi-rs/latest/
[iroh]: https://docs.iroh.computer/what-is-iroh
[iroh-ffi]: https://github.com/n0-computer/iroh-ffi
[nostr-1]: https://github.com/nostr-protocol/nips/blob/master/01.md
[nostr-10]: https://github.com/nostr-protocol/nips/blob/master/10.md
[nostr-23]: https://github.com/nostr-protocol/nips/blob/master/23.md
[mermaid-config]: https://mermaid.js.org/config/schema-docs/config.html
[katex-options]: https://katex.org/docs/options.html
[mdx]: https://mdxjs.com/docs/what-is-mdx/
