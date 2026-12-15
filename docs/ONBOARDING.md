# Account setup and crossposting

First launch offers an [offline community invitation](COMMUNITY.md) or local
mode. Membership belongs to the profile’s hybrid membership key. After accepting,
users can proceed without a provider, create an account through Bluesky’s
hosted browser flow, or connect an existing account. The app only enables
discovery through the provider setup when the user confirms **Join MDT**.

```mermaid
flowchart TD
  Start[Open MDT] --> Invite[Check and countersign invitation]
  Start --> Local[Start locally]
  Local --> Resume[Network: accept an invitation]
  Resume --> Invite
  Invite --> Offline[Continue without a provider]
  Invite --> Choose[Choose an account]
  Choose --> Blue[Bluesky: create or sign in through browser]
  Choose --> X[X: browser sign-in]
  Choose --> Substack[Substack: publication URL]
  Blue & X & Substack --> Consent[Join MDT + choose imports]
  Consent --> Home[Open Home immediately]
  Consent --> Network[Announce peer and discover connections]
  Consent --> Import[Import connections then history in background]
  Import --> Library[Private library]
```

## Try MDT with one friend

Choose **Start locally for now** to skip provider sign-in, history import
and discovery. Calls and shared drafts still need internet access. On an
empty home feed, choose one of these paths.

- **Open Clips** opens the call screen. Select **Host a call**, check your
  microphone and camera, then choose **Create invite**. Send the link
  privately to one person. They can join from their browser. Recording
  requires both people to agree.
- **Start a draft** opens the composer. Type a line, then select
  **Write together** to invite a friend. Share the link privately. Review
  the text and attribution together before publishing. Published posts
  are public, including posts addressed to circles.
- **Find people and manage sharing** opens Network. Community invitations
  and [community trackers](TRACKER.md#community-trackers) are separate
  from a call link. Pausing peer uploads leaves discovery and downloads
  available.

Vibe is optional. Check the attached context before sending a message.
Cloud models receive that context. See [library access and approvals](VIBE.md#library-tools-and-approvals).

## Provider capabilities

| Provider | Connection | History | Publishing |
| --- | --- | --- | --- |
| Bluesky | Verified OAuth sign-in | Public post records, media, following and followers | Supported adapter; plain text, links, mentions, supported media |
| X | OAuth with MDT's registered public client ID | Available timeline and graph; paid access; archive ZIP for older posts | Supported adapter; paid API access required |
| Substack | Public publication feed, **not account authentication** | Recent feed posts; author export for complete history | No supported general publishing integration implemented |

Bluesky DIDs remain the canonical verified identity. A feed URL does not prove
Substack ownership. X sign-in does not create a canonical MDT handle or a portable
tracker identity attestation. See [identity semantics](IDENTITY.md).

The ready screen describes public discovery and the Bluesky identity proof. Only
explicitly public MDT posts are eligible for tracker caching. Imports remain
private. Importing graph edges never uploads private contacts.

History import defaults on for Bluesky and Substack. X defaults off because its
history and graph endpoints consume paid API credits; users can opt in or import
an archive later. No purchases or automatic credit recharge are configured here.

## Durable setup and recovery

`onboarding.toml` in the profile is authoritative. It stores the selected provider,
completion state, import phase and whether connections finished. It contains no
OAuth tokens. Existing provider settings, cursors and OS credential storage remain
the source for connection details and resumable imports.

The app/daemon runs one import worker independently of the tracker heartbeat.
Queued or interrupted running imports resume on startup. Ordinary failures become
`needs_attention`; **Retry setup** resumes saved cursors. Cancelled graph import
does not start history import. Other graph failures still allow history import to
try, with both errors retained when needed. Completion is idempotent; local-only
setup can later be upgraded to a connected account.

Home reports pending imports and tracker problems. Finishing the welcome screen
does not claim the tracker accepted the peer. Tracker outages do not prevent local
writing. The CLI's typed request schema exposes `onboarding_status`,
`onboarding_complete` and `onboarding_retry` through the same authenticated local
bridge as desktop.

Social login connects a provider to the device's existing key. It **does not
recover that key on another device**. Preserve a private profile backup; do not
share a raw profile. Multi-device key recovery is separate work.

## Crossposting experience

The composer keeps MDT enabled and offers individual Bluesky and X switches,
connected handles, **Select all connected**, and a platform count on Publish.
Selections remain explicit and are not silently enabled by sign-in. Connecting
an account is available directly from the composer.

Previews show the plain-text projection and platform limits before publishing.
Unsupported media or overlong content must be fixed or that destination deselected.
MDT retains the complete Markdown. There is no silent truncation or automatic
thread splitting. Each selected platform has its own durable delivery receipt;
the most recent crosspost's results also appear below the composer. Retrying an
uncertain X delivery still requires checking whether the first request published.

X's official pricing, checked November 27, 2026, lists $0.015 per ordinary create
request and $0.20 for one containing a URL. This is billed to the developer app's
credit balance. Media operations and reads can incur additional costs. Pricing
can change; the UI links to [X's current pricing](https://docs.x.com/x-api/getting-started/pricing).

Substack's [official MCP integration](https://support.substack.com/hc/en-us/articles/50834026608916-How-to-connect-Substack-to-your-AI-Assistant)
is restricted to Bestseller publication admins, serves read-only analytics and
settings, and cannot publish posts or Notes. It is not a general login/publishing
solution for MDT. A supported publishing API or separately designed manual export
flow is needed before offering a working third publishing switch.

## Release checks and remaining dependencies

- Backend tests cover absent accounts, local mode, upgrading later, idempotency,
  restart recovery and retry through the live local agent bridge.
- Browser UI checks use explicit mock provider responses; they do not count as
  live OAuth or publishing verification.
- Native macOS checks exercise first launch, validation and local fallback.
- The existing `crs.land` profile completed the new setup and a live import:
  one new post, 157 duplicate records and no import failures. Existing device
  identity was retained. Public relay readiness is a separate network check.
  A subsequent discovery announced the peer successfully; fresh Bluesky identity
  linking encountered a macOS Keychain access cancellation. This remains a live
  verification dependency until the OS permits access to the stored grant.
- Bluesky's previously verified live import is recorded in [SOCIAL.md](SOCIAL.md).
- X live login and publishing require MDT's public app Client ID and API credits.
- A live Substack feed connection from the CLI timed out while curl reached the
  same URL; archive parsing is covered separately. Native feed connectivity is
  not verified by the browser fixtures.
- Live crossposting receipts have not been generated by these UI checks.
- Mobile production OAuth metadata and callback routing remain release work;
  the responsive UI alone does not establish mobile sign-in support.
