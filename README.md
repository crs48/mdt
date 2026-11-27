# MDT — Markdown Tweet

A public, peer-to-peer social app where posts are portable Markdown documents.

Write on your phone or computer, follow people, and exchange signed posts directly.
Anyone can read a published post. Following selects what appears in your feed and
what your device keeps; it does not grant permission to read.

Sign in with **Twitter/X or Bluesky** and automatically build your history from
existing posts, preserving their original dates, links, and conversation context.
Connect the other account later to bring both histories into one profile.

**Write once, publish to MDT, X, and Bluesky.** Choose destinations in the composer
and remember the selection. Each destination gets a preview and its own delivery
status; a provider outage never blocks local publishing or the peer network.

## A fresh start

MDT is a new implementation with its own domain model, protocol, storage, and UI.
xNet is background research and lessons learned. Build directly on focused,
maintained libraries rather than importing xNet crates or its application structure.

Performance is a primary design requirement: immediate local interactions, bounded
memory and network work, fast catch-up, and considerate mobile battery use. Measure
release builds and real phones before choosing the final UI stack.

## Verifiable authorship

Each published Markdown file carries its signing metadata and digital signature.
The author's private key signs the document; the public key lets anyone verify it
offline. A changed body or signed metadata fails verification. The private key
never travels with the document.

A valid signature establishes control of a key and integrity of the signed content.
The app shows separately how that key is linked to a person or social account.
It does not label a signed claim as factually true. Imported posts retain their
source provenance and are identified as imports.

## Document format

Start with **Markdown plus Mermaid diagrams and LaTeX math**:

- Ordinary Markdown for prose, headings, links, lists, quotations, and code.
- Fenced `mermaid` blocks for diagrams.
- `$...$` for inline math and `$$...$$` for display equations.
- Keep the original source readable and exportable as `.md`.

MDX is a possible later extension for interactive components. It is outside the
initial format; future clients should opt into it explicitly.

## Project status

Research and initial product direction. There is no runnable MDT app yet.

The [initial exploration](docs/explorations/0000_%5B_%5D_MDT_MARKDOWN_TWEET_XNET_GPUI_AND_EXPO.md)
records the architecture, performance goals, framework comparison, provider
integrations, and first implementation and validation steps.

## Proposed foundation

- **Rust core:** signed documents, local SQLite storage, durable publishing queue,
  and iroh peer connections.
- **Client experiments:** Tauri 2 with React on desktop/mobile and a focused GPUI
  desktop comparison. Choose using measured latency, memory, energy, and editing
  quality. Tauri offers a shared Markdown/diagram/math renderer.
- **Alternative clients:** GPUI for a GPU-rendered Rust desktop interface;
  Expo/React Native for native mobile controls. Keep the core independent so
  either remains possible.
- **Portable posts:** a readable `.md` file with embedded signing metadata;
  verification does not require a sidecar or an MDT server.
- **Availability:** direct peer exchange with replaceable routing infrastructure
  and optional peers that retain public posts while phones sleep.
- **Provider adapters:** isolated history import and publishing for X and Bluesky,
  with durable queues, bounded concurrency, and independent failures.

These are recommendations to validate, not finalized framework or protocol decisions.

```mermaid
flowchart LR
  UI[Desktop or mobile client] --> Core[Rust MDT core]
  Core --> Local[SQLite and Markdown export]
  Core <-->|iroh| Friend[Another person's device]
  Core <-->|iroh| Seed[Optional persistent public replica]
  Core --> Queue[Durable publishing queue]
  Queue --> X[X API]
  Queue --> Bluesky[Bluesky PDS]
```

## Public presence and discovery

The owned domains **mdt.sh** and **mdtweet.com** provide the initial public face.
Proposed routing:

| Address | Role |
| --- | --- |
| `mdtweet.com` | Website, downloads, and public profiles/post pages |
| `mdt.sh/p/<post-id>` | Short share link to the corresponding public post page |
| `tracker.mdt.sh` | Expiring advertisements of which peers offer a post |

The tracker returns candidate providers. Clients fetch and verify signed documents
independently. Persistent seed peers and a read-only web gateway keep public links
useful when phone/desktop authors are offline. These are separate roles even if
initially hosted together. A tracker listing is not a guarantee that a copy is
reachable or retained forever.

This is a proposed domain/service layout; DNS and hosting have not been configured.

## First useful experience

1. Sign in with Twitter/X or Bluesky; create or restore the associated MDT identity.
2. Import existing posts automatically, with resumable progress and original dates.
3. Write a new Markdown post offline; select MDT, X, and/or Bluesky destinations.
   Save immediately and deliver to the selected networks as connectivity allows.
4. Follow someone through a profile link or QR code and exchange posts.
5. Read offline or retrieve a post from a peer after its author disconnects.
6. Export and re-import history without losing signatures or source references.

Bluesky backfill can read the account's current public repository. X's standard
timeline is limited to 3,200 recent posts; older public history needs paid
full-archive search or a user-provided X archive. Deleted or unavailable records
cannot be promised. The exploration documents these limits and implementation
sources. Import progress must distinguish complete, partial, and blocked states.

Imported history appears locally immediately. The proposed onboarding flow also
lets the user choose whether to share that history on MDT; importing an archive
must not accidentally publish protected posts or private archive data.

Start with social sign-in, historical post import, Markdown, diagrams, math,
replies, profiles, follows, and publishing to connected networks. Preserve imported
attachment references and show missing media. Full media mirroring, global search,
and algorithmic ranking remain later work.

MDT retains the complete Markdown document. External previews adapt it to each
platform: readable text, optional diagram/equation images, or an excerpt with an
available public link. Never silently truncate, split into threads, or claim a
destination succeeded when it did not. Imported history is not automatically
posted back to other networks.

Public availability does not guarantee discovery or permanent storage. Deleting a
post can ask cooperating peers to remove it; it cannot recall copies already made.
