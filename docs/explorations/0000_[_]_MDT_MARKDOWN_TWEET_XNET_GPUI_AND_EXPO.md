# MDT: Markdown Tweet, xNet reuse, and native clients

**Research date:** November 26, 2026 (America/Los_Angeles).

**Status:** research complete; implementation proposed, not started.

**Confirmed product direction:** public posts, readable by everyone, like Twitter;
mobile and desktop applications; Markdown with Mermaid diagrams and LaTeX math;
MDX as a possible later extension; peer-to-peer sharing;
Twitter/X or Bluesky sign-in with automatic import of existing post history.

## 🎯 Problem and recommendation

MDT should make a short public post something you possess: readable Markdown,
verifiable authorship, stable references, and copies that can travel between people.
Following someone selects a feed and replication policy. It is not a private-room
membership operation.

The first visit should already feel inhabited: sign in with Twitter/X or Bluesky
and watch existing posts populate a dated history. Both providers are initial
product requirements. Import completeness is bounded by what each source exposes.

**Start by testing a small Rust core with Tauri 2 on desktop and mobile.** Tauri
mobile is a first-class candidate here, not just a desktop fallback. It can retain
the Rust/React division already present in xNet and avoid adding a separate Expo
binding layer. Web rendering also makes Mermaid and KaTeX integration more direct.
Keep GPUI as a desktop alternative and Expo as a mobile alternative
if the editing and platform-integration experiments favor them. This is an
engineering recommendation, not a measured performance result.

The strongest xNet reuse is its current signed-public-post and replication code.
Its older universal CRDT platform is much broader than this product needs.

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

### What to reuse from current xNet

| Existing implementation | Evidence | MDT use and adaptation |
| --- | --- | --- |
| Rust library independent of Tauri | `crates/network/Cargo.toml`, `lib.rs` | Extract a small domain library; the existing crate also includes rooms, media, moderation, HTTP services, and tracker policy. It is not a minimal SDK. |
| iroh endpoint and peer requests | `peer.rs`, `model.rs` | Reuse connection setup and bounded exchange patterns. The inspected workspace pins iroh `1.4.1`. Give MDT its own protocol identifier. |
| Signed public posts and replies | `model.rs`, `peer.rs::publish_post` | Reuse verification and bounds concepts. Current posts are plain strings capped at 280 characters, not Markdown documents. |
| SQLite copies and follow subscriptions | `replication.rs` | Closest match: follow an author, retain signed posts, fetch from available providers, and serve copies. |
| Signed versioned profiles and local feeds | `profiles.rs`, `docs/people.md` | Reuse monotonic profile updates, paginated cached feeds, and explicit stale/error states. |
| Storage budgets and moderation | `replication.rs`, `moderation.rs` | Adapt bounded retention and local blocking for public participation. |
| Tauri commands and React UI | `apps/desktop/src-tauri`, `apps/desktop/ui` | Useful shell and interaction reference. Build a smaller responsive MDT client. |

Sources: [network crate][x-crate], [signed models][x-model], [peer implementation][x-peer],
[replication][x-replication], [profiles][x-profiles], [following behavior][x-people],
[moderation][x-moderation], [desktop shell][x-shell].

Four differences prevent simply renaming xNet:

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

Do not carry over the retired generic node store, Yjs collaboration layer, entire
social-import framework, or private-room protocol. Do extract the focused X archive
parsing and provenance patterns now that history import is an initial requirement.
The archived [X importer][x-importer] handles tweets, replies, long-form note tweets,
source IDs, and URL entities. It also handles unrelated private archive buckets;
MDT should import only the requested post/profile data. Its public-bucket labels
must not be treated as proof that an account's tweets were public.

The current xNet desktop already implements Bluesky OAuth through Jacquard, with
issuer/subject checks, PKCE, DPoP, and ephemeral tokens. Its identity-only flow
does not import historical posts. Reuse it as a starting point, then adapt native
callbacks and add the importer. [xNet identity boundaries][x-identity]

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

**Assessment:** the best initial route for code reuse and a compact project.
Its mobile UX must earn that recommendation in a real device experiment.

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
| **Tauri desktop + Tauri mobile** | React components and client contract across targets | Tauri commands to shared core | Recommended first experiment; closest to xNet |
| **GPUI desktop + Tauri mobile** | Domain types and behavior; separate presentation | Rust desktop calls; Tauri mobile commands | Specialized desktop while keeping mobile Rust integration simple |
| **GPUI desktop + Expo mobile** | Domain types and behavior; separate presentation | Rust desktop calls; mobile native bindings | Specialized desktop and React Native mobile controls |
| **Tauri desktop + Expo mobile** | Some TypeScript logic; DOM and native UI remain different | Tauri commands plus mobile bindings | Familiar xNet desktop with a separate native mobile UI |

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

## Markdown documents and protocol shape

Use Markdown as the authored body and portable file format. Use a versioned signed
envelope for authorship and machine-readable references. YAML formatting should
not determine signature validity.

Proposed export bundle:

```text
posts/<event-id>.md          exact UTF-8 Markdown body
posts/<event-id>.json        signed envelope containing the same body and metadata
manifest.json               export version, included IDs, completeness information
```

The duplicated body keeps the signed event self-contained and the `.md` directly
readable. Import must verify the envelope and compare the two bodies exactly.
Editing an exported `.md` creates a draft; it cannot preserve the old signature.
An ordinary Markdown import without a sidecar is also an unsigned draft.

Illustrative body:

```markdown
Small thought: **a post can be a document you own**.

Following up on [Alice's idea](mdt://post/<event-id>).

- Write offline
- Share directly
- Keep a readable copy
```

Proposed event payload, before adding its hash and signature:

```json
{
  "format": "mdt.event.v1",
  "kind": "post",
  "author": "<stable-author-public-key>",
  "signer": "<authorized-signing-public-key>",
  "created_at": 1795737600,
  "nonce": "<random-id>",
  "reply_to": null,
  "body_format": "mdt.markdown.v1",
  "body_markdown": "Small thought: **a post can be a document you own**."
}
```

This is an API sketch, not an accepted wire specification. Before interoperability,
specify exact canonical encoding, integer ranges, unknown-field handling, signature
algorithm, and test vectors. One candidate is canonical payload bytes prefixed by
a protocol domain, SHA-256 for event identity, and Ed25519 signing of that hash.
Include all semantic metadata in the signed payload. Preserve body bytes; do not
silently normalize whitespace or Unicode while verifying or exporting.

For the isolated transport experiment, each installation can be a separate test
author. The actual onboarding flow uses provider sign-in. Before a usable
phone-plus-desktop release, define stable author identity,
device enrollment, revocation, and recovery. Device transport keys must not silently
become the permanent social identity. A self-asserted author field is not delegation.
This is a protocol design task, not something the current xNet account hint solves.

Use native key-storage adapters and keep signing secrets out of the UI API. The
historical Expo README's Secure Enclave wording should not be inherited as a
guarantee: Expo documents Keychain storage on iOS and Keystore-backed encrypted
storage on Android. Protected storage is not account recovery. [SecureStore][securestore]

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
prioritize xNet's iroh path and Markdown round-trip. Do not promise compatibility
by putting Markdown into an arbitrary short-note event.

## Implementation checklist

### Research completed in this change

- [x] Inspect active xNet networking, post models, profiles, replication, and shell.
- [x] Inspect archived Expo and Markdown/social portability work.
- [x] Confirm public readership and include Tauri mobile in the comparison.
- [x] Research current primary documentation for GPUI, Expo, Tauri, iroh, and Nostr.
- [x] Research X/Bluesky sign-in, historical API limits, and archive/repository import paths.
- [x] Specify initial Markdown, Mermaid, and math scope, with MDX reserved for later exploration.
- [x] Record a recommendation, protocol boundaries, and staged validation work.

### Gate 0: prove account and history import

- [ ] Adapt xNet's Bluesky OAuth for MDT native callbacks and verify stable account IDs.
- [ ] Register/configure the X native OAuth client and select a budgeted history-access path.
- [ ] Implement automatic resumable Bluesky post backfill from the resolved PDS.
- [ ] Implement automatic X timeline import and full-archive backfill where access permits.
- [ ] Adapt xNet's X archive parser as the missing-history fallback, without executing archive JavaScript.
- [ ] Preserve provenance, dates, threads, long posts, and attachment references; deduplicate overlapping imports.
- [ ] Show partial/paused/completed import states and let users continue using the app during import.

### Gate 1: prove the mobile and transport boundary

- [ ] Create `crates/mdt-core` and a small Tauri React client with desktop/mobile entry points.
- [ ] Define the experiment's event format, separate MDT protocol ID, and bounded peer exchange.
- [ ] Save a draft, atomically publish to local storage/outbox, and restart without data loss.
- [ ] Exchange and verify a post between desktop and a physical phone.
- [ ] Let a second peer serve that post after the original author closes the app.
- [ ] Suspend/resume the phone and switch Wi-Fi/cellular with recoverable sync state.
- [ ] Test keyboard, selection, IME, safe areas, navigation, and screen-reader use.
- [ ] Render a post containing prose, code, a Mermaid diagram, and inline/display math on both clients offline.
- [ ] Decide whether Tauri meets the mobile requirements; record evidence before adopting it.

### Gate 2: compare alternatives only where needed

- [ ] Build a GPUI composer/feed experiment if desktop interaction needs justify it.
- [ ] Test Expo native bindings if Tauri mobile fails a specific required workflow.
- [ ] Pin compatible dependency versions and record per-platform runtime verification.

### Gate 3: make the public MVP usable

- [ ] Implement stable authors, explicit device enrollment, revocation, and recovery.
- [ ] Add profiles, follow/unfollow, chronological feed, replies, and profile QR links.
- [ ] Add byte-preserving Markdown export/import with verification and completeness reporting.
- [ ] Add author deletion requests, local mute/block, input limits, and bounded retention.
- [ ] Support configurable seed/index services and understandable availability states.
- [ ] Build and verify installable apps on each supported OS before claiming support.

## Validation checklist

These are future implementation checks. None has been run against an MDT app.

- [ ] Modified body, author, reply target, or signature is rejected.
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

## Next action

Begin with Bluesky sign-in and history import, then connect that history and a new
Markdown post to the phone-to-desktop experiment. Build X sign-in/import against
its actual access configuration, with the archive path available before claiming
complete history support. This tests onboarding value alongside Tauri's mobile
editing and peer lifecycle. Keep the domain crate reusable so a later UI choice
does not force a new data or network protocol.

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
[x-archive]: https://help.x.com/en/managing-your-account/how-to-download-your-x-archive
[bsky-list]: https://github.com/bluesky-social/atproto/blob/main/lexicons/com/atproto/repo/listRecords.json
[bsky-repo]: https://github.com/bluesky-social/atproto/blob/main/lexicons/com/atproto/sync/getRepo.json
[bsky-export]: https://atproto.com/blog/repo-export
[bsky-oauth]: https://atproto.com/specs/oauth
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
