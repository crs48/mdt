# iOS resolver compatibility

Vendored from the unmodified crates.io `n0-dns-resolver` 0.1.1 release (MIT OR Apache-2.0). Upstream: https://github.com/n0-computer/n0-dns-resolver.

Only `Cargo.toml`, `src/system_config.rs`, and the added `src/system_config/ios.rs` differ from upstream source. The iOS build selects `netdev` 0.47's public libresolv-based DNS reader rather than SystemConfiguration's unavailable dynamic-store API. Other targets retain their upstream resolver. Missing system DNS retains upstream's existing public-resolver fallback. iOS search domains and scoped VPN DNS are not provided by this adapter; MDT uses fully qualified service names.

Iroh 1.5 brings netwatch 0.20.2 / netdev 0.47, which also replaces unavailable iOS interface APIs. Remove this patch when the upstream resolver supports iOS and a full simulator link passes. The Swift/Kotlin seeding policy is independent of this compatibility change.
