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
