# Contributing to MDT

MDT is MIT-licensed software. Contributions are accepted under the same license.
The project is a fresh implementation; do not copy code from xNet or introduce its
crates as dependencies. Prefer small functional transformations and explicit
state transitions.

Use Node 24+, pnpm 10, and a Rust 1.97+ toolchain. Install the native
[Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your OS.

```sh
pnpm install --frozen-lockfile
pnpm build
cargo test -p mdt-core -p mdt-net
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
pnpm desktop
```

To check the standalone website export with a temporary author and a simulated tracker, run the following from the repository root.

```sh
cargo build --locked -p mdt-cli
npm ci --ignore-scripts --prefix apps/site
node scripts/check-website.mjs
```

Changes to signed data, peer messages, or media handling need adversarial tests
as well as successful round trips. Keep imports local unless explicitly shared.
Keep all network and file processing bounded. Do not add executable MDX, raw HTML,
remote image loading, or untrusted code execution to the renderer.

Use conventional commits with a short subject and explanatory bullets. Include
what changed, relevant tests, and any unverified platform behavior in a pull
request. Update the implementation checklist as work is verified. Check in both
lockfiles; generated native projects, private profiles, and signing keys stay out
of Git.

No contribution agreement or copyright assignment is required. Dependencies keep
their own licenses; MDT's MIT license applies to this project's original code.

## Desktop versions

While MDT is pre-1.0, each release gets the largest bump required by commits that touch [desktop inputs](scripts/desktop-inputs.mjs) since the previous desktop release. When adding an embedded asset or a new build dependency, update the input list and its test. Landing page edits alone leave the desktop version unchanged. Use a Conventional Commit subject, including in the final title of a squash merge.

| Commit example | Next version from `0.2.7` | Release notes |
| --- | --- | --- |
| `fix(sync): recover interrupted downloads` | `0.2.8` | Fixes |
| `perf: speed up search` or other changes | `0.2.8` | Improvements |
| `feat(calls): add live captions` | `0.3.0` | New features |
| `refactor(files)!: change the export format` | `0.3.0` | Breaking changes with an upgrade warning |

For any incompatible change, add `!` before the colon or include a `BREAKING CHANGE:` or `BREAKING-CHANGE:` footer. Use the footer to tell people who is affected, what to keep, and how to upgrade. Its text appears in the release notes.

```text
feat(files)!: change the export format

BREAKING CHANGE: Export your drafts with the previous version before upgrading.
  Keep the old files until you have checked the new imports.
```

Automatic releases stay on `0.x.x`. Moving to 1.0 requires a deliberate change to the release policy.
