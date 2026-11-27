# Completing MDT

This checklist tracks the remaining end-to-end work. An unchecked item is not a working feature. Live-provider validation is separate from local integration tests.

- [x] Signed Markdown documents, media verification and peer replication.
- [x] Monochrome desktop/mobile layouts and a local AI workspace.
- [x] Agent-friendly JSON CLI, schemas, idempotent posting and local app bridge.
- [x] Resumable social history and relationship import; private local vCard storage.
- [x] Persist and refresh Bluesky OAuth credentials in the OS credential store.
- [x] Crosspost with previews, media handling, durable delivery state and safe retry (live receipts remain to be validated).
- [x] Run a tracker with expiring signed presence and a verified Bluesky binding endpoint (live account linking remains to validate; X attestation is not implemented).
- [x] Discover imported connections, synchronize their posts and report new matches (verified loopback integration; live provider binding still needs validation).
- [x] Serve public post pages on MDT hosting.
- [ ] Serve production native OAuth metadata/callbacks on MDT hosting.
- [x] Complete the live Bluesky sign-in/import flow for `crs.land`: 157 posts, 11 media files, 42 following and 7 followers.
- [ ] Complete the live X sign-in/import flow (public OAuth Client ID required).
- [x] Compile the shared native app for the iOS simulator target.
- [ ] Validate complete mobile builds, lifecycle and mobile sign-in behavior.
- [ ] Implement opt-in contact discovery with verified enrollment and a reviewed privacy protocol; never upload contacts or ordinary identifier hashes to the public tracker.
- [ ] Verify the complete app, CLI, tracker and provider delivery flows and document limits.

```mermaid
flowchart LR
  UI[Desktop / mobile] --> Core[Signed local library]
  CLI[Agent CLI] --> Core
  Core <--> Peers[Peer posts and media]
  Core --> Outbox[Durable social deliveries]
  Outbox --> Providers[Bluesky / X]
  Core <--> Tracker[Public identity and provider index]
  Private[Private local contacts] --> Discovery[Separate opt-in private discovery]
```
