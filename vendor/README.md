# Rust dependency patches

Four dependencies currently require local overrides to build against the same supported RustCrypto versions. [The complete diff](rustcrypto.patch) covers all changes to code and manifests. The source check compares the checked-in files with the SHA-256 pinned crates.io packages from the previous lockfile. It includes the upstream Rust source, library manifests, readmes, bundled data and licenses. The Jacquard packages omit the MPL 2.0 license text, so it is included from the [upstream repository](https://tangled.org/nonbinary.computer/jacquard).

| Library | Change |
| --- | --- |
| crypto_box 0.9.1 | Use curve25519-dalek 5.1 for sealed boxes. |
| jacquard-common 0.12.2 | Use current signature, ECDSA and Ed25519 types. Omit declarations for external integration tests. |
| jacquard-oauth 0.12.2 | Update elliptic-curve and signing dependencies. Use the OS-backed key generator and the slice constructor. Disable jose-jwk's default features so the client loads only the required curves. |
| jose-jwk 0.1.2 | Update P-256 and P-384 and use their SEC1 conversion API. |

Run `python3 scripts/check-rust-patches.py` to verify the files. To review a change, run it with `--print` and compare the output with `vendor/rustcrypto.patch`. Never regenerate the patch without reviewing the diff. Remove these overrides as upstream versions support the current dependencies. Rerun the workspace tests, the signing and pairing checks and an unfiltered `cargo audit`.

The [n0-dns-resolver platform patch](n0-dns-resolver/MDT-PATCH.md) is separate.
