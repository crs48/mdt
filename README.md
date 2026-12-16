# MDT — Markdown Tweet

**Signed Markdown, shared peer to peer.** A fresh, MIT-licensed social app for
people who want to own their words and the files that go with them.

Project account: [@mdt.sh on Bluesky](https://bsky.app/profile/mdt.sh).

This repository now contains a working **early desktop prototype**, a shared
Rust core, a command-line client, and a hosted public tracker/viewer. Posts are public. A single `.md` file carries
its author key and signature; images, videos, and other attachments travel between
peers as verified, content-addressed files.

## Community trackers

In **Your network**, open **Community trackers** to explore
[tracker.mdt.sh](https://tracker.mdt.sh/v1/communities) or another operator's
directory. Check the full witness key through a trusted channel before
subscribing. You choose which public posts to send to each community.

[![Deploy on Railway](https://railway.com/button.svg)](https://railway.com/new/template/9O4A66)

[Host a lightweight community on Railway](deploy/railway/README.md) ·
[CLI and desktop subscriptions](docs/TRACKER.md#community-trackers) ·
[How timestamp quorums work](docs/WITNESSES.md)

**This preview uses a new signing format.** Use a fresh profile for v4.
Keep earlier profiles and the matching app version for access to older posts.
See [signing keys and recovery](docs/SIGNING_KEYS.md).

## Try it

[Download MDT for macOS, Windows, or Linux](https://mdt.sh/#download). [Desktop previews](https://github.com/crs48/mdt/releases/latest) follow successful builds of `main`. The Mac app is ad-hoc signed without notarization and the Windows installer is unsigned. See [release details](apps/landing/README.md#publishing) for formats and verification.

### Build from source

Install Node 24+, pnpm 10, Rust 1.97+, and the
[Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your platform.

```sh
pnpm install --frozen-lockfile
pnpm desktop
```

Set your display name in **Your profile**, write a post, add attachments, preview,
and publish. In **Your network**, enable discovery to match verified social connections and download their posts. Manual peer tickets also work. Keep the app open for direct peer availability; replicas and the optional public cache can serve posts while you are offline.

```sh
# Native macOS app bundle (development build)
pnpm tauri build --debug --bundles app --config apps/desktop/src-tauri/tauri.conf.json

# Core, transport, and integrity checks
cargo test --locked -p mdt-core -p mdt-net -p mdt-social
cargo clippy --workspace --all-targets -- -D warnings
pnpm build
```

The native entry point supports Tauri mobile project generation, native power/Wi-Fi
seeding policy, and mobile file pickers. See [mobile behavior and release checks](docs/MOBILE.md). Physical
phone builds, full file round trips, and iOS/Android distribution have
**not yet been validated**. This is not a production release.

## Connect privately

Choose Signal, Telegram, X, or Bluesky in **Profile → Account → Private connections**. Use **Connect** in People to exchange contact links or send a call or shared draft invitation. On a post, choose **Want to talk about this?** to send its author a private invitation. Check **Activity** for replies. [How delivery and privacy work](docs/CONNECT.md)

## Turn your profile into a website

Open **Your profile → Personal website**, choose a theme, and add a short bio, a portrait, links, or a pinned post. Under **People**, introduce someone by website or MDT key, explain why you recommend them and optionally link to a favorite piece of theirs. Following from a website asks for confirmation in MDT.

Under **Publish**, export to a dedicated folder. GitHub Pages is the default. Push the folder to a separate public repository and enable GitHub Actions in its Pages settings. The snapshot includes your recent public standalone posts and media. Readers can use the site and RSS without an account or a running MDT server. You can keep editing the exported CSS and templates between exports.

For automatic updates, choose scheduled GitHub Pages builds or a live server on Railway, Vercel or a VPS. Both use your public tracker cache. See the [hosting guide](apps/site/README.md) and [CLI instructions](docs/CLI.md#personal-websites).

## What works

- Hybrid Ed25519 and ML-DSA-44 signatures over canonical Markdown and metadata.
  Compact archive proofs preserve immutable post IDs and witness receipts.
- Bluesky verification for circle participation, public posts with opaque audience IDs, private `handle/o/slug` addresses and encrypted roster delivery to members. [Circle format and invitations](docs/PROTOCOL.md#public-posts-addressed-to-circles).
- Offline publishing, saved text drafts, SQLite transactions, chronological feed,
  replies, profile names, follow/unfollow, and a local publication record.
- Markdown, fenced Mermaid diagrams, inline/display LaTeX math, and local fonts.
- Images, video, and files: signed attachment manifests, streaming peer transfer,
  size/hash verification, local rendering, file saving, and replica availability.
- Bounded iroh peer exchange with separate transport keys, durable cursors, and
  idempotent replication. Manual sync and bounded background discovery download signed posts and media.
- Native export/import of signed `.md`/`.mdt` plus adjacent `media/`, or `.mdt.zip` bundles. Imported
  files stay local; they do not become public automatically.
- Browser sign-in adapters for Bluesky and X, automatic resumable history import,
  and an X archive ZIP importer that includes media. Live account verification
  requires completing browser sign-in; X also needs a registered public Client ID.
- Account-first onboarding with background imports, retry and local mode. The
  composer offers explicit Bluesky/X switches and separate delivery receipts.
  See [onboarding and crossposting](docs/ONBOARDING.md) for provider limits.
- Full Bluesky @handles resolve to verified DIDs before new posts are signed.
  Imported X @usernames use hashed legacy aliases; they are not canonical identities.
- A JSON CLI for profiles, posts, verification, local/network search, targeted fetching, peer sync, provider import, identity lookup and alias hashing.
- Expiring signed tracker presence, verified Bluesky account bindings, public post caching, automatic connection matching and persistent join notices.
- A public Markdown viewer at [tracker.mdt.sh](https://tracker.mdt.sh) and [mdtweet.com](https://mdtweet.com) that verifies author signatures in the browser.

A signature means **this key signed this content**. It is not proof of factual
truth or a human/social account identity. The desktop app and CLI keep author
signing seeds in the OS credential store. Paired devices sign text requests with their own keys. Only the primary
device can approve requests for publication under the primary author key. Read the [recovery guide](docs/SIGNING_KEYS.md) before changing
devices and [SECURITY.md](SECURITY.md) before reporting a security concern.

## Media is part of the post

Each signed attachment descriptor includes its SHA-256 hash, filename, MIME type,
and byte length. Recipients download the original bytes, check them, and retain
verified copies for other peers. The public viewer checks the signed hash and
length before offering a download. Choose a file to load a preview on demand.
Unsupported formats remain download-only. A signature cannot establish that a
file is safe to open.

```mermaid
flowchart LR
  Write[Markdown + files] --> Sign[Sign document + media hashes]
  Sign --> Local[SQLite + local blob store]
  Local <-->|Verified peer exchange| Friend[Friend's device]
  Friend <-->|Author can be offline| Reader[Another reader]
  Local --> Export[Portable .md + .media folder]
```

Current limits: 32 files per post, 50 MiB per file, 100 MiB combined; 256 KiB
Markdown bodies; 512 MiB each for stored post data and media. Media downloads are
bounded and retried during later syncs. Automatic eviction and partial-download
resume are future work. External Markdown image URLs are references; attach the
file to distribute a copy through MDT.

## Command line

Use separate profile directories when running several peers on one machine. One
process owns each writable profile; CLI posts and sync commands use the running
app's authenticated local bridge, and read-only queries can run concurrently.

```sh
cargo run -p mdt-cli -- --profile .local/alice init --name Alice
cargo run -p mdt-cli -- --profile .local/alice post hello.md --attach photo.png
cargo run -p mdt-cli -- --profile .local/alice serve
# In another terminal, paste the emitted ticket:
cargo run -p mdt-cli -- --profile .local/bob sync 'mdt1:…'

cargo run -p mdt-cli -- verify exported-post.md

# Install the standalone `mdt` command:
cargo install --path crates/mdt-cli --locked
mdt --profile .local/alice login bluesky --handle alice.bsky.social
mdt --profile .local/alice login x --client-id YOUR_PUBLIC_CLIENT_ID
mdt --profile .local/alice import-x-archive /path/to/twitter-archive.zip
mdt --profile .local/alice import-history bluesky
mdt x-alias Alice
```

`serve --local-only` and `sync --local-only` use loopback only, without public
relays/discovery. Normal mode uses iroh's Number 0 relay and discovery defaults.
Both CLI and native export/import support the Markdown document and its adjacent media folder.

## Architecture and next steps

The implementation is independent of xNet. Tauri + React is the initial client;
the Rust crates keep protocol, storage, and transport independent of that UI.
Interactive controls use [Vercel UI SDK](https://ui-sdk.dev/docs/react/components),
with Tailwind CSS 4 and shadcn-style semantic theme tokens. SDK packages are pinned
to the same beta version; component behavior stays in the SDK and MDT owns styling.
Native file dialogs continue to stream attachments through Rust. No shadcn component
runtime is installed. See [UI conventions](docs/UI.md).

Native Shell has a matched macOS benchmark: lower startup time and memory, with
additional integration and rendering work required. Tauri + React remains the
current app. See [measurements and decision](docs/UI_FRAMEWORK_COMPARISON.md).
GPUI and Expo have not been benchmarked against this implementation.

| Area | Status |
| --- | --- |
| Signed Markdown, storage, peer posts and media | Implemented and locally tested |
| Tauri desktop client | Implemented; macOS is the current validation platform |
| Tauri mobile | Native power/Wi-Fi policy, mobile file workflows, and shared feature UI; see [validation and remaining release work](docs/MOBILE.md) |
| X/Bluesky OAuth, automatic history import | Live Bluesky login/history/media/relationships validated; X needs a public OAuth Client ID for live validation |
| Legacy X aliases | Deterministic import references and local OAuth account lookup; peer directory/proof exchange pending |
| Publish to MDT, X, and Bluesky together | Previews, atomic outbox and provider media adapters implemented; live provider validation pending |
| Tracker, public cache, web viewer, public links | Deployed on tracker.mdt.sh and mdtweet.com; see tracker limits |
| Identity recovery, device delegation, deletion requests | Planned |
| MDX | Later consideration; initial documents are Markdown |

Sign-in starts history import automatically. Imports preserve source dates,
provenance, replies/quotes as original links, long text, and attached media, and
remain local. X timeline access stops at its provider limit; use the complete
archive ZIP for older posts. See [provider setup and limits](docs/SOCIAL.md) and
[identity and alias semantics](docs/IDENTITY.md). Crossposting adapters and durable retry state are implemented; live provider delivery receipts remain to be validated.

The landing page is at **mdt.sh**. The tracker and public viewer run at **tracker.mdt.sh** and **mdtweet.com**. See [tracker setup, agent commands and trust model](docs/TRACKER.md), and [portable hosting tiers: Compose, Railway, Kubernetes and Pulumi](docs/HOSTING.md).

The [portable file proposal](docs/explorations/0001_%5B_%5D_PORTABLE_MDT_FILE_FORMAT_AND_REBUILDABLE_FILESYSTEM.md) now has an implemented storage and tooling layer. Signed files plus a private journal back the rebuildable core SQLite index; the proposed next-version identity and YAML changes remain separate work. See [implemented file workflows](docs/FILES.md).

- [Implemented protocol and limits](docs/PROTOCOL.md)
- [Measured core baseline](docs/PERFORMANCE.md)
- [Research, framework comparisons, and implementation checklist](docs/explorations/0000_%5B_%5D_MDT_MARKDOWN_TWEET_XNET_GPUI_AND_EXPO.md)
- [Contributing](CONTRIBUTING.md) · [MIT license](LICENSE)

### Agents and local AI

The [CLI and MCP server](docs/CLI.md#mcp) share tools with [Vibe](docs/VIBE.md#library-tools-and-approvals). Run `mdt tools` to see the available actions or `mdt mcp` for read-only access from another app.

In Vibe, attach your library and ask Codex, Claude or a local model to find conversations about a topic. Enable tracker search or action proposals separately. Review and approve each proposed change in Vibe or from a trusted terminal. Private contact matching is a separate design; the public tracker must never contain phone numbers, emails, or their ordinary hashes. See [contact discovery](docs/CONTACT_DISCOVERY.md).

### Portable files

Retained posts live as signed Markdown plus adjacent media. Signed metadata determines author/root/revision paths, so a flat collection can reconstruct its folder layout and SQLite indexes. Edits create new signed files with explicit ancestry; concurrent branches remain visible until merged. Every file ID hashes the complete sealed file; earlier prototype formats are unsupported. Signed withdrawals remove a post and its revisions from public discovery and serving while retaining local files by default; see [withdrawal and retention](docs/WITHDRAWALS.md). Use `mdt withdraw ID`, `mdt revise ID FILE`, `mdt history ID`, `mdt library export DIR --flat`, `mdt library import DIR`, and `mdt library organize`; an opt-in ready-directory watcher supports agent publication. The local library can contain private imports: share a public-only export instead of the raw profile. See [file format, storage and recovery](docs/FILES.md).

## Substack and articles

Connect a publication feed or import its full author export ZIP, preserving titles,
subtitles, dates, Markdown formatting and inline media as signed local MDT files.
Feed copies may be excerpts; exports can supply complete paid posts. Nothing is
published automatically, and subscriber lists and drafts are excluded. A publication
connection is not verified Substack account login. Bluesky remains canonical identity.

Use **Write an article** in the composer, or publish a Markdown file through the CLI.
See [Substack imports and long-form posts](docs/SUBSTACK.md) for commands and limits.

## Local network lab

Run `python3 scripts/lab.py check` for bounded network regression checks, or `python3 scripts/lab.py daily` for three timing passes plus a retained sampling profile. `watch-start` runs checks and profiles after code changes. The [local testing guide](docs/LOCAL_TESTING.md) covers setup, isolated Linux delay/loss tests, stress/soak scenarios, profile history, and regression warnings.
