# MDT on mobile

Mobile uses the same Tauri/React client and Rust storage, signatures, revisions,
withdrawals, imports, peer downloads, crossposting, and agent API as desktop.
Battery policy restricts **serving copies to peers**, not ordinary use.
This is a development build; the release checklist below distinguishes working
shared code from remaining device and provider verification.

## When a phone seeds

All of these conditions must be true:

- Seeding is enabled in Network → Share with the network.
- The OS reports external power and Wi-Fi on the active network path.
- The connection is unmetered and Low Data Mode/Data Saver is off.
- Low Power Mode/Battery Saver is off.
- MDT is in the foreground and the observation is no older than 45 seconds.

Unknown information pauses sharing. Saved `full` or `unmetered` CLI settings
cannot override native mobile observations. Desktop policies remain unchanged.

```mermaid
stateDiagram-v2
    [*] --> Paused
    Paused --> Serving: Enabled + power + unmetered Wi-Fi + foreground
    Serving --> Paused: Unplug / path change / power saver / background / stale
    Serving --> Paused: User turns sharing off
    note right of Paused
      Read, write, import, download,
      and crosspost remain available.
    end note
```

iOS uses battery and lifecycle notifications plus `NWPathMonitor`; Android uses
battery broadcasts, `ConnectivityManager`, `PowerManager`, and activity lifecycle
callbacks. Observations originate in native code, with no webview or agent API
for overriding them. A 20-second heartbeat refreshes observations. Native events
close established serving connections; a two-second timer catches stale state.
Every request and media chunk also checks current policy.

Eligible phones serve at most two concurrent sessions, 64 MiB per session,
a shared 64 MiB burst, 8 MiB/minute refill, and 120 requests/minute. Reconnecting
or toggling power cannot reset the budget. Media transfers still restart whole
files, so exhausted sessions leave media pending for a later retry.

Paused phones stop refreshing tracker availability announcements. Existing
leases can remain until they expire; the phone nevertheless refuses incoming
content requests. User-enabled caching of **their own** public posts to a tracker
continues as part of publishing. Receiving content and tracker queries remain
available on cellular. This is not an offline or zero-network-traffic setting.

Automatic discovery and queued onboarding imports wait for a foreground app.
An already-running import may finish work before the OS suspends it. There is no
background service, background execution entitlement, or guarantee of uploads
while the app is closed. Resume uses persisted cursors and jobs.

## Feature behavior

| Feature | Mobile behavior |
|---|---|
| Home, Network, Library, Vibe, Profile | All tabs available; black-and-white layout with safe-area spacing |
| Markdown, media, revisions, withdrawals | Shared signed-file and database-cache implementation |
| Reading and peer downloads | Available while seeding is paused |
| Attachments and archives | iOS copies selected documents; Android document URIs stream into bounded temporary files |
| Export posts | Native destination picker exports a ZIP containing the Markdown and available media; missing media is reported |
| Export media and generated views | Native destination picker writes actual bytes before reporting success |
| Vibe | OpenAI-compatible model server; explicit opt-in for a trusted private LAN IP |
| Codex/Claude CLI adapters | Desktop executables; unavailable on mobile |
| Social login/import/crosspost | Shared integration code; mobile OAuth release work still required |

`localhost` on a phone refers to that phone. To use a model running on a computer,
enable local-network access in Vibe and enter its private IP. Public destinations,
DNS hostnames other than localhost, link-local metadata addresses, URL credentials,
and redirects remain disallowed. HTTP is unencrypted; use a trusted network.
Private imports remain excluded from model context unless explicitly enabled.

The file importer bounds Android URI copying and rejects unsafe provider names.
Temporary staging remains alive throughout the operation and is removed afterward.
Single Markdown files may lack adjacent media after a mobile picker copies them;
use the ZIP bundle to move a complete post between apps.

## Development and verification

```sh
pnpm tauri ios init
pnpm tauri ios build --debug --target aarch64-sim --no-sign --ci
pnpm tauri android init
pnpm tauri android dev
```

Run these commands from the repository root; the iOS configuration references a
checked-in XcodeGen template that links libresolv. Use the Tauri prerequisites
for Xcode or Android SDK/NDK setup. Generated projects
remain ignored. The native device plugin lives in `crates/mdt-mobile`; the
seeding controller lives in `crates/mdt-net`.

Iroh 1.5/netdev 0.47 supplies public iOS interface discovery. A small, licensed
vendor patch makes n0-dns-resolver 0.1.1 use that same public iOS DNS support;
see [the patch record](../vendor/n0-dns-resolver/MDT-PATCH.md). The checked-in
Xcode template explicitly links the public libresolv library. Without these changes,
the previous dependencies compiled Rust but failed the final iOS app link.

- [x] Test every mobile eligibility condition, stale observations, and saved-setting bypass attempts.
- [x] Test real QUIC downloads on battery, serving on powered Wi-Fi, and closing an established connection when eligibility changes.
- [x] Test bounded file copying, file URL decoding, and unsafe filename rejection.
- [x] Test explicit LAN model consent and rejection of public/link-local destinations.
- [x] Check mobile UI navigation, seeding toggle, Vibe controls, and horizontal overflow using browser fixtures.
- [x] Build and link the complete iOS simulator application, including native Swift plugins (November 27, 2026). The debug build still emits a C-object deployment-target warning and a large unwind-table warning; minimum-iOS-version and release-performance validation remain open.
- [ ] Verify native iOS simulator startup and pause/resume behavior. The fresh iOS 26.5 simulator stalled in OS data migration during this run; this is not counted as a successful app launch.
- [ ] Verify Android native compilation and device behavior with a current SDK/NDK.
- [ ] Exercise unplugging, metered Wi-Fi, cellular handover, battery saver, and low data mode on physical devices.
- [ ] Verify Files/Photos/document-provider import and export round trips on physical iOS and Android.
- [ ] Deploy production OAuth client metadata and mobile callback return handling; verify live Bluesky/X login and crossposting on both mobile platforms.
- [ ] Verify sustained phone performance, storage pressure, and large media transfers.

Substack remains feed/archive import, with no supported automatic publishing
integration. X requires an app Client ID and API access. These are shared product
limitations, not consequences of the seeding policy.

Native API references: [Apple NWPathMonitor](https://developer.apple.com/documentation/network/nwpathmonitor),
[Android network state](https://developer.android.com/develop/connectivity/network-ops/reading-network-state),
and [Tauri mobile plugins](https://v2.tauri.app/develop/plugins/develop-mobile/).
