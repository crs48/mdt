# MDT — Markdown Tweet

A public, peer-to-peer social app where posts are portable Markdown documents.

Write on your phone or computer, follow people, and exchange signed posts directly.
Anyone can read a published post. Following selects what appears in your feed and
what your device keeps; it does not grant permission to read.

Sign in with **Twitter/X or Bluesky** and automatically build your history from
existing posts, preserving their original dates, links, and conversation context.
Connect the other account later to bring both histories into one profile.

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
reviews the current and archived xNet code, compares Tauri, GPUI, and Expo,
and defines the first implementation and validation steps.

## Proposed foundation

- **Rust core:** signed documents, local SQLite storage, durable publishing queue,
  and iroh peer connections.
- **First client experiment:** Tauri 2 with React on desktop, iOS, and Android.
  This offers the closest fit to the current xNet code.
- **Alternative clients:** GPUI for a GPU-rendered Rust desktop interface;
  Expo/React Native for native mobile controls. Keep the core independent so
  either remains possible.
- **Portable posts:** a readable `.md` file plus a signed metadata sidecar.
- **Availability:** direct peer exchange with replaceable routing infrastructure
  and optional peers that retain public posts while phones sleep.

These are recommendations to validate, not finalized framework or protocol decisions.

```mermaid
flowchart LR
  UI[Desktop or mobile client] --> Core[Rust MDT core]
  Core --> Local[SQLite and Markdown export]
  Core <-->|iroh| Friend[Another person's device]
  Core <-->|iroh| Seed[Optional persistent public replica]
```

## First useful experience

1. Sign in with Twitter/X or Bluesky; create or restore the associated MDT identity.
2. Import existing posts automatically, with resumable progress and original dates.
3. Write a new Markdown post offline; publish locally and show sharing as pending.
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
replies, profiles, and follows. Preserve imported attachment references and show missing
media. Treat full media mirroring, global search, algorithmic ranking, and posting
back to the connected networks as later work.

Public availability does not guarantee discovery or permanent storage. Deleting a
post can ask cooperating peers to remove it; it cannot recall copies already made.
