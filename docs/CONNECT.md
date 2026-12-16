# Private connections

From **Profile → Account → Private connections**, choose a preferred messenger. Leave it blank if you only want to receive requests or invite people to calls and drafts. Saving a link keeps it on this device. It stays out of your public profile, posts, website, and the agent API.

| Service | What to enter | What opens |
| --- | --- | --- |
| Signal | The unique username link from **QR Code or Link** | Signal’s username link |
| Telegram | A username such as `@lake_walks` or its t.me link | The Telegram account link |
| X (Twitter) | A handle or an x.com or twitter.com profile link | The profile on X |
| Bluesky | A full handle or bsky.app profile link | The Bluesky profile |

MDT rejects phone-number links, emails, unrecognized services, and links with extra actions or tracking parameters. Check what your chosen service reveals about you. Opening a link hands it to the default browser or app, where account permissions determine whether you can start a chat. MDT never sends a message there automatically. Check the other person's identity before sharing anything sensitive. A signed card establishes who supplied the link, without verifying ownership of the external account.

## Start a conversation

- On another author's MDT post, choose **… → Want to talk about this?** Review the post and choose **Send invitation**. The optional checkbox includes your current link for this invitation only. The recipient's Activity shows an excerpt from their local post. Imported posts don't offer this shortcut.
- Choose **Connect privately** on a profile, **People → Connect**, or **Network → People → Connect privately** to request a contact link, send your own, or prepare a call or shared draft. A signed post or earlier invitation from this author supplies the encryption address.
- **Call now** opens the host setup. Preview your camera and microphone, create the invite, check the recipient and choose **Send invite**. **Write together** opens the composer so you can review the text before sharing the draft. Only its host can publish. Anyone who obtains a room link can try to join. See [joining a call or shared draft](NATIVE-INVITES.md).
- Use a post's share menu to copy its web link and open a saved contact's messenger. Paste it yourself. The post must be available through the configured tracker for the web link to work.

**Activity → Private invitations** lets you respond or dismiss silently. Dismissing an invitation leaves any received contact link in **Profile → Account → Shared with you**. **Forget** removes that author's saved card and current invitations and cancels their queued outgoing items on this device. A new authorized invitation can establish contact again. Removing your own link cannot recall copies someone has received.

## Who can reach you

Contact requests, talk invitations and shared drafts default to mutuals. You can choose anyone or nobody. Calls have a separate setting for mutuals, selected people or nobody. A direct card response to a request, talk invitation or card you just sent can still arrive while that exchange is active. Blocks take precedence.

Mutuals use MDT follows. Your app checks your local follows and the sender signs their own follow claim. Another client can misrepresent its own follows. Imported social connections alone do not qualify. **Automatic sharing is off by default.** Turn it on only if you trust everyone you follow. It responds to an authorized mutual's contact request. A talk invitation never triggers an automatic reply.

## Delivery and retention

Both people need a compatible client and the same tracker. Connect shares the encrypted circle mailbox and its background sync switch. When sync is paused, invitations wait locally. **Sync now** checks both circles and private invitations once. Background checks normally run every 45–75 seconds while the desktop app is running. A relay acknowledgment cannot tell you whether someone received or opened an invitation.

Each person has one latest invitation of each kind from a given sender. A newer invitation of that kind replaces the previous one. Requests, talk invitations and contact card notices expire after three days. Call links last up to three minutes and draft links up to four hours. Hosts can end a session earlier. Expiry hides invitations and stops queued uploads. Saved contact links remain until forgotten or replaced.

The signed contents include the recipient, action, lifetime, revision and follow claim. The client encrypts them for that recipient using the [circle mailbox](PROTOCOL.md#public-posts-addressed-to-circles). Relay operators can see routing, timing, size and account lookups. Their storage retains the latest ciphertext per slot, with a shared limit of 512 slots per inbox. Expiry and dismissal do not guarantee erasure. The local journal retains encrypted history and metadata, including author IDs. Keep profile backups private.

## Local checks

Run with the repository's pinned Node and Rust toolchains. The desktop fixture needs Playwright, Chromium and ffmpeg. It simulates native IPC, media and external app launches. The tracker test exercises HTTP handlers and SQLite in process with temporary profiles.

```sh
cargo test --locked -p mdt-core
cargo test --locked -p mdt-tracker --features server --test connect
pnpm build
pnpm build:web
node tests/desktop/connect.cjs
node tests/desktop/invites.cjs
node tests/desktop/collab.cjs
```
