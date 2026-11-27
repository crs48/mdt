# Prototype validation — 2026-11-26

Local platform: Apple M1 Max, macOS 26.7. No mobile or other desktop-platform
result is implied by this record. CI definitions are committed; hosted CI has
not run because this checkout has no configured remote.

- [x] Rust core and network integration tests pass (10 tests).
- [x] Workspace Clippy, including all targets, passes with warnings denied.
- [x] Rust formatting and TypeScript checks pass.
- [x] Production frontend assets build, with Markdown and Mermaid loaded on demand.
- [x] Tauri packages a standalone macOS `.app` using the debug Rust profile.
- [x] Launch the packaged app through the native UI without a Vite server.
- [x] Edit a profile name, compose a post, and preview Markdown, Mermaid, and math.
- [x] Attach a PNG through the native picker and publish it with the signed post.
- [x] Display the local image and verified-signature state in the native feed.
- [x] Export signed Markdown and an adjacent media directory through the native UI.
- [x] Verify that exported `.md` offline using the Rust CLI.
- [x] Independently verify the exported JCS payload, SHA-256 ID, and Ed25519
  signature with Node/OpenSSL; reject a changed payload.
- [x] Independently hash the exported PNG and compare it byte for byte to the source.
- [x] Three loopback peers exchange 66 posts and an attachment across page boundaries;
  a replica serves the original document and bytes after the author disconnects.
- [x] Repeated peer sync adds zero duplicate posts.
- [x] A missing file does not prevent downloading other available files from the same peer.
- [x] Invalid signature batches never advance a saved cursor.
- [x] Tampered media and path-traversal hashes are rejected; draft-only media is not served.
- [x] Profile locking, restart persistence, atomic publication, and draft clearing work.
- [x] Keyset pagination covers 101 posts without gaps; follow and block filters work.
- [x] Excessive JSON-escaping expansion cannot create an unsendable imported document.
- [x] Record the initial [release-core performance baseline](PERFORMANCE.md).

Remaining release gates include physical-phone behavior, cross-network direct and
relay tests, interrupted-video transfers, native video codec coverage, accessibility
with assistive technology, multi-device identities, account-provider integrations,
tracker/gateway hosting, installer signing/notarization, and security review.
The current app is an initial local prototype, not a released social network.

## UI SDK migration

- [x] TypeScript and the production Vite/Tailwind build pass.
- [x] Rebuild and launch the standalone macOS bundle with UI SDK controls.
- [x] Write/Preview expose tab semantics and support arrow-key selection.
- [x] Markdown/math preview renders and the draft survives switching tabs.
- [x] Profile fields have associated labels; saving displays a dismissible SDK toast.
- [x] Existing signed post, Mermaid diagram, math, and verified image still render.

This pass did not repeat the unchanged Rust protocol tests or validate mobile devices.

## Social import, aliases, and monochrome layout

- [x] All 23 core, transport, social, callback, archive, and alias tests pass.
- [x] Workspace Clippy passes with warnings denied; Rust formatting and production frontend build pass.
- [x] CLI imports a complete ZIP with an image, repeats with zero duplicates, exports the post, and verifies its signature.
- [x] CLI resolves the public `bsky.app` handle to its DID and current PDS using live HTTPS discovery.
- [x] Native invalid-handle sign-in shows a useful error without opening the browser.
- [x] Native ZIP picker imports one fixture post and one verified image; counts show complete with zero failures.
- [x] Imported date, literal currency, source attribution, and hashed X alias render in the native feed.
- [x] Clicking an unknown legacy alias reports unresolved instead of fabricating an account match.
- [x] Rebuild and launch monochrome social layout at desktop and approximately 390 CSS-pixel widths.
- [x] Desktop sidebar/timeline and mobile bottom navigation/compose control display correctly; mobile profile navigation works.
- [x] Existing Markdown, math, Mermaid, signatures, and media still render after the layout change.
- [ ] Live user consent, provider token refresh, and full authenticated account history import.
- [ ] Registered MDT X public Client ID and enabled API access.
- [ ] Physical iOS/Android UI, keyboard, OAuth callbacks, and media validation.
- [ ] Portable X alias ownership proofs and peer discovery.

The local archive and UI fixtures are synthetic. No real account sign-in or global alias resolution is implied by these checks. Imported media preserves its original colors; application chrome uses only neutral colors.

## Agent CLI and Vibe (2026-11-27)

- Added tests for authenticated local app/daemon access, rejected unauthorized requests, persisted publication idempotency and conflicts, read-only access while the app holds its profile, private scope, blocked authors, pagination, and streamed UTF-8 model bytes.
- Real CLI integration (`python3 scripts/check-agent-cli.py`) passed against isolated temporary profiles: daemon posting, stdin, JSON RPC, attachments, retries, conflict errors, pagination, signed reads, exit status, and concurrent MCP access.
- Native Vibe discovered the existing Ollama models and used `llama3.2:latest` to call a library tool and report the single public fixture post. A manual HTML preview loaded the same count through `window.mdt.stats()`.
- Native preview isolation check: an attempted `snapshot` invocation returned “Views cannot use native app commands”; a fetch to an external HTTPS origin was blocked. The preview retained scoped catalog access.
- The small local model printed a `set_view` request as text on one generation. The UI now recovers only HTML drafts from that exact fenced JSON shape, without executing printed tools. Model output quality remains model-dependent.
- Claude/Codex CLI flags were checked against installed help. Real cloud generation through those adapters has not been validated. Native contact permissions, private contact discovery, tracker identity proofs, and real-account OAuth still require further work.

## Relationships and local contacts (2026-11-27)

- Graph tests cover checkpoints, resumable pages, mutual relationships, refresh pruning only at completion, provider partial errors, and exclusion of extra private provider fields.
- Contact tests cover vCard 3.0 parsing, escaped names, local deduplication/update, size/version boundaries, atomic rejection, and count-only summaries. The real CLI integration also imports and deduplicates a vCard while the daemon is running.
- Native Profile imported a synthetic vCard through the file picker and displayed one contact and one public social handle. No actual address book was accessed.
- Public Bluesky following and follower endpoints were checked with `limit=1`, confirming both response shapes and pagination. This is not an end-to-end OAuth test or proof of complete account imports.
- Native Vibe cancellation now visibly reports “Stopped / Generation stopped” with an active Stop control. The 390px mobile layout keeps the chat composer and Send button accessible, with all five navigation tabs and no overlapping post button. Desktop layout was restored after the check.
- Workspace Clippy with `-D warnings`, TypeScript checking, native debug bundling, graph/contact tests, and the CLI integration script passed. Public tracker matching, private friend notifications, real provider account validation, crossposting, and mobile device builds remain unvalidated or unimplemented as described in their feature docs.
