# MDT — Markdown Tweet

**Signed Markdown, shared peer to peer.** A fresh, MIT-licensed social app for
people who want to own their words and the files that go with them.

This repository now contains a working **early desktop prototype**, a shared
Rust core, and a command-line client. Posts are public. A single `.md` file carries
its author key and signature; images, videos, and other attachments travel between
peers as verified, content-addressed files.

## Try it

Install Node 24+, pnpm 10, Rust 1.97+, and the
[Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your platform.

```sh
pnpm install --frozen-lockfile
pnpm desktop
```

Set your display name in **Your profile**, write a post, add attachments, preview,
and publish. In **Your network**, exchange peer tickets and sync. Keep the app
open to offer public posts and media to other peers. A replica can serve the
complete post after the original author goes offline.

```sh
# Native macOS app bundle (development build)
pnpm tauri build --debug --bundles app --config apps/desktop/src-tauri/tauri.conf.json

# Core, transport, and integrity checks
cargo test --locked -p mdt-core -p mdt-net
cargo clippy --workspace --all-targets -- -D warnings
pnpm build
```

The native entry point also supports Tauri mobile project generation. Physical
phone builds, file pickers, lifecycle behavior, and iOS/Android distribution have
**not yet been validated**. This is not a production release.

## What works

- Ed25519 author signatures over canonical Markdown and metadata; offline
  verification, strict headers, and tamper rejection.
- Offline publishing, saved text drafts, SQLite transactions, chronological feed,
  replies, profile names, follow/unfollow, and a local publication record.
- Markdown, fenced Mermaid diagrams, inline/display LaTeX math, and local fonts.
- Images, video, and files: signed attachment manifests, streaming peer transfer,
  size/hash verification, local rendering, file saving, and replica availability.
- Bounded iroh peer exchange with separate transport keys, durable cursors, and
  idempotent replication. Sync is currently manual and pulls from a chosen peer.
- Native export/import of signed `.md` plus a neighboring `.media` folder. Imported
  files stay local; they do not become public automatically.
- A CLI for profiles, posting with attachments, verifying, feeds, and peer sync.

A signature means **this key signed this content**. It is not proof of factual
truth or a human/social account identity. The prototype stores its private key in
an OS-permission-restricted profile file; recovery, keychain storage, multi-device
identity, and revocation are still open work. See [SECURITY.md](SECURITY.md).

## Media is part of the post

Each signed attachment descriptor includes its SHA-256 hash, filename, MIME type,
and byte length. Recipients download the original bytes, check them, and retain
verified copies for other peers. An unavailable file stays visibly pending.

```mermaid
flowchart LR
  Write[Markdown + files] --> Sign[Sign document + media hashes]
  Sign --> Local[SQLite + local blob store]
  Local <-->|Verified peer exchange| Friend[Friend's device]
  Friend <-->|Author can be offline| Reader[Another reader]
  Local --> Export[Portable .md + .media folder]
```

Current limits: eight files per post, 50 MiB per file, 100 MiB combined; 16 KiB new
Markdown bodies; 512 MiB each for stored post data and media. Media downloads are
bounded and retried during later syncs. Automatic eviction and partial-download
resume are future work. External Markdown image URLs are references; attach the
file to distribute a copy through MDT.

## Command line

Use separate profile directories when running several peers on one machine. Only
one process can open a profile at a time.

```sh
cargo run -p mdt-cli -- --profile .local/alice init --name Alice
cargo run -p mdt-cli -- --profile .local/alice post hello.md --attach photo.png
cargo run -p mdt-cli -- --profile .local/alice serve
# In another terminal, paste the emitted ticket:
cargo run -p mdt-cli -- --profile .local/bob sync 'mdt1:…'

cargo run -p mdt-cli -- verify exported-post.md
```

`serve --local-only` and `sync --local-only` use loopback only, without public
relays/discovery. Normal mode uses iroh's Number 0 relay and discovery defaults.
The CLI's `export`/`import` currently operate on the Markdown document; use the
native client for the accompanying media folder.

## Architecture and next steps

The implementation is independent of xNet. Tauri + React is the initial client;
the Rust crates keep protocol, storage, and transport independent of that UI.
Interactive controls use [Vercel UI SDK](https://ui-sdk.dev/docs/react/components),
with Tailwind CSS 4 and shadcn-style semantic theme tokens. SDK packages are pinned
to the same beta version; component behavior stays in the SDK and MDT owns styling.
Native file dialogs continue to stream attachments through Rust. No shadcn component
runtime is installed. See [UI conventions](docs/UI.md).

GPUI remains a desktop comparison candidate and Expo an alternative mobile
client. Neither has been benchmarked against this implementation yet.

| Area | Status |
| --- | --- |
| Signed Markdown, storage, peer posts and media | Implemented and locally tested |
| Tauri desktop client | Implemented; macOS is the current validation platform |
| Tauri mobile | Shared entry point; physical-device validation pending |
| X/Bluesky OAuth, automatic history import | Planned; no connected-account flow yet |
| Publish to MDT, X, and Bluesky together | MDT works; provider adapters/previews/queues pending |
| Tracker, seed, web viewer, public links | Designed; not implemented or deployed |
| Identity recovery, device delegation, deletion requests | Planned |
| MDX | Later consideration; initial documents are Markdown |

The product direction remains social sign-in, automatic historical import, and
posting to all selected platforms. History adapters must preserve dates,
provenance, threads, and media, report incomplete retrieval, and avoid re-export
loops. The current `source` storage model is groundwork, not a provider integration.

Owned domains **mdt.sh** and **mdtweet.com** are reserved for the public app face,
short links, and a replaceable tracker at `tracker.mdt.sh`. No DNS or hosting was
changed. There is no public Git remote configured in this local checkout yet.

- [Implemented protocol and limits](docs/PROTOCOL.md)
- [Measured core baseline](docs/PERFORMANCE.md)
- [Research, framework comparisons, and implementation checklist](docs/explorations/0000_%5B_%5D_MDT_MARKDOWN_TWEET_XNET_GPUI_AND_EXPO.md)
- [Contributing](CONTRIBUTING.md) · [MIT license](LICENSE)
