# Offline community invitations

MDT keeps one community per profile. **Community** shows local posts by trusted
authors plus your own posts. **Following** uses your subscriptions. **Explore**
shows the wider set of posts on the device. Existing blocks and withdrawals
apply in all three. Membership affects curation. Public posts, direct tickets,
and the public tracker remain open.

## Request an invitation

On the welcome screen, choose **Request an invitation**. Use the same MDT
profile to accept the reply. Each request is signed by this profile, can
include a one-line introduction of up to 200 characters and lasts 30 days.

- **Ask a friend** creates a link you can send privately without an account.
  Its fragment contains your introduction and public key. Anyone with the
  link can read it. MDT can verify it offline, even if mdt.sh is down.
- **Find people** checks accounts you follow, starting with mutual follows,
  or looks up a specific handle. Only members who opened a public inbox
  appear. You can have three active requests to distinct accounts and one
  general public request per Bluesky account. Use **Check my requests** to
  withdraw a request or review a direct reply.
- **Ask on Bluesky** creates a general public request. Opening a draft is
  optional. Review and publish the post yourself.

Members can paste a link under **Network → Invitation requests**. Check the
key with your friend before confirming. A signature proves control of a key
but cannot tell you who sent a private link. Dismissing a request is local
and silent. Approval spends one invitation. Retrying for the same pending
key reuses it.

```mermaid
flowchart TD
  A[Sign a request] --> B[Share a link]
  A --> C[Address a public request to a member]
  B --> D[Member reviews the request]
  C --> D
  D --> E[Dismiss locally]
  D --> F[Confirm invitation]
  F -->|Shared or general link| G[Return signed Markdown privately]
  F -->|Direct request| H[Publish a key-bound reply]
  G --> I[Paste under Use an offline invitation]
  H --> J[Check my requests]
  I --> K[Verify community and accept]
  J --> K
```

### Public requests and discovery

Connecting Bluesky alone does not list you. Choose **Check inbox settings**
and **Open public inbox** to publish a signed membership proof with the
supporting endorsements and credits. Close the inbox to stop discovery.
Existing connections may need to reconnect to grant write access.

MDT checks contacts on demand, 16 at a time, using up to 100 follows and
100 followers for inbox discovery. There is no global queue or push
notification. Send the link separately if the recipient might miss it.

The public AT Protocol collection `sh.mdt.community.request` holds the
opt-in listing at `inbox`, active requests at `self`, and direct replies at
`answer-<request hash>`. Even directed requests expose the introduction,
recipient DID and requester key. Replies expose a signed invitation and its
supporting proof. Only the requesting key can accept it. MDT attempts to
withdraw this profile’s published requests after joining. Expiration and
withdrawal do not erase posts, replies or archived copies. Private links
remain valid until expiry.

## Invite a Bluesky handle

1. In **Network → Invite friends**, enter a full handle and select **Find
   account**. Check the resolved account. Connect your own Bluesky account
   if prompted, then choose **Create invite link**. This reserves a slot
   and publishes a signed ticket in your public AT Protocol repository.
2. **Copy link** lets you send it directly. **Share on Bluesky** opens a
   draft with the mention and link. Review it in Bluesky before posting.
   The public post is optional. The invitation is bound to the original DID
   even if another account later takes the handle.
3. The recipient can paste either the invitation link or a Bluesky post URL
   into the welcome screen or **Network**. After checking the sender, sign
   in as the invited account and choose **Accept invitation**.
4. Keep the inviting profile online or reopen it later. MDT checks outstanding
   tickets on startup and about once a minute. **Check now** requests an
   immediate check. The recipient can reopen the invite screen to resume.
   Existing Bluesky connections may need **Reconnect Bluesky** to authorize
   the new collection.

```mermaid
sequenceDiagram
    participant A as Inviter
    participant AP as Inviter PDS
    participant B as Recipient
    participant BP as Recipient PDS
    A->>AP: Publish signed ticket naming recipient DID
    A-->>B: Share public link or post
    B->>AP: Fetch ticket and check signature
    B->>BP: Publish key claim signed over this ticket
    A->>BP: Read exact claim from recipient repository
    A->>A: Verify claim and durably bind the first key
    A->>AP: Publish key-specific grant with supporting proof
    B->>AP: Retrieve grant
    B->>B: Verify issuer, slot and root, then countersign
```

The link contains the issuer DID and a digest of the signed ticket fields.
The landing page reads the link fragment locally. No MDT invitation service
is involved. Both devices need access to Bluesky during the exchange, but
they need not be online at the same time. Subsequent membership checks use
the ordinary offline graph. Forwarding the link grants no access.

Tickets, claims and grants in `sh.mdt.community.invite` are public even when
the link is shared privately. The grant exposes the supporting endorsement
path and any receipts required to justify earned slots. The first claimant
key verified in the invited repository wins. Keep the same MDT profile
throughout. Deleting a post or stopping checks does not revoke a grant.

## Start with two devices offline

1. On the founding device open **Network → Start an independent community**.
   Confirm **Use my founding key**. A new profile also offers this during setup.
2. On the second device open **Accept an invitation → Copy my membership key**.
   Send that public key to the founder. Never share `author.key`.
3. The founder pastes the public key into **Network → Invite friends** and
   sends the complete signed Markdown via **Copy invitation**. If a message
   service reformats Markdown, send the text as a file and paste its contents.
4. The recipient checks the inviter and founding keys with the founder,
   pastes the invitation, and selects **Verify and accept**. Either continue
   without an account or use the browser to sign in or create a Bluesky account.
5. Exchange direct peer tickets in Network and sync **in both directions**.
   A recipient can already invite others offline. The original inviter sees
   the acceptance after pulling a graph containing it.

```mermaid
sequenceDiagram
    participant A as Founder
    participant B as Friend
    participant C as Friend of friend
    B->>A: MDT membership key
    A->>B: Signed Markdown offer and public proof
    B->>B: Verify root, slot and signatures, then countersign
    C->>B: MDT membership key
    B->>C: Signed offer with accepted parent edge
    C->>C: Verify the chain locally
    A->>B: Pull over a direct ticket
    B-->>A: Accepted edges and signed thanks
```

## Hybrid membership signatures

Every v2 invitation, acceptance, Bluesky ticket and claim, request, inbox
listing and contribution receipt requires **both Ed25519 and ML-DSA-44**.
The membership key shown under **Use an offline invitation** is a 64-character
commitment to the Ed25519 post key and the ML-DSA verification key. Copy this
membership key for invitations. A profile's ordinary post key alone cannot
receive an invitation. The community feed, block list and contribution checks
use the Ed25519 key from verified membership proofs to identify authors.
Post signatures on this branch remain Ed25519. [NIST FIPS 204](https://csrc.nist.gov/pubs/fips/204/final)
defines ML-DSA. MDT verifies the membership
proof locally without consulting a central membership service.

```mermaid
flowchart LR
    P[Membership proof] --> K{Both keys match membership ID?}
    K -->|Yes| E{Ed25519 valid?}
    E -->|Yes| Q{ML-DSA-44 valid?}
    Q -->|Yes| R[Check recipient, root and slot rules]
    K -->|No| X[Reject]
    E -->|No| X
    Q -->|No| X
```

These signatures authenticate the MDT key. They provide no confidentiality.
Bluesky account ownership, repository availability and handle resolution
still depend on the provider. Verify keys separately when that matters.

### Wire format

Both signatures cover `"MDT membership v2\0" || raw membership ID || typed message`,
where the domain ends in a single zero byte. The unpadded base64url proof
encodes the Ed25519 key (32 bytes), ML-DSA-44 key (1,312), Ed25519 signature
(64) and ML-DSA-44 signature (2,420), in that order. Verifiers recompute the
membership ID from the two keys. Classical control messages and document
proofs cannot substitute for membership proofs.

Private links encode the membership ID, issuance time and introduction once,
followed by a dot and the 5,104-character proof. Share the complete link
in a channel that preserves long URLs. Public links stay short by referencing
the signed repository record. Offline invitations have a v2 Markdown heading
and an `MDT2:` proof.

## Trust and storage

An unpinned build allows explicit creation of an independent community or
trusting the first invitation. For a distribution dedicated to one community,
set `MDT_COMMUNITY_ROOT` at compile time to the founder’s 64-character lowercase
public membership key. A pinned build rejects other roots. Peer traffic can never
select or replace the root.

Keep `community.json` with the profile. The ML-DSA signing seed is derived
from the existing signing credential with a separate domain. A profile
protected by the OS keychain also needs its original credential. Copying
the community file alone cannot recover the signing keys.
The MDT key signs endorsements. Bluesky OAuth can associate a social identity,
but signing in on a second device alone does not restore the key or membership.
Avoid issuing invitations from divergent copies of the same profile.

## Invitations and rewards

- Members start with two numbered slots. Creating an offer reserves its slot
  permanently. Reopening a pending offer for the same key reuses the slot.
- Each group of three distinct trusted members who thank you unlocks one
  additional slot, up to five slots total. Reply likes and seeding count
  together. Repeated transfers and likes by one person count once.
- During author sync, a reader who receives new verified posts or media can
  sign seeding thanks. When preparing a graph, MDT checks the local public
  log for likes on native member replies. A signed thanks already shared
  persists if the like is withdrawn. These are attestations by members.
  Colluding members can exaggerate activity.
- Endorsements and thanks are public to peers who know the root. They reveal
  the membership and post keys and the type of contribution. They omit content IDs,
  filenames and transfer sizes. Unaccepted offers stay local until shared.
- Two accepted recipients for one slot invalidate both paths when discovered.
  Another independent endorsement can preserve membership. Clients calculate
  reachability from the root until no additional members qualify. A disconnected
  cycle cannot grant itself membership.

## Early limits

The optional final stream in author sync compares graph hashes and pulls a
bounded full graph on mismatch. A failed community stream leaves the post sync
intact. Matching graphs cost only the small request and empty reply. There is
no background membership server, global sequence, or guarantee of immediate
agreement. The graph is capped at 2 MiB. Portable invitations and public
listings are limited to 640 KiB. For larger graphs, offline invitations use
only the proof needed to support the offer. At capacity new records
will fail to merge. Larger deployments need incremental proofs and compaction.

The desktop and authenticated local API share `community_status`,
`community_found`, `community_invite` (recipient), and `community_accept`
(invitation and root). Run the offline checks with an unpinned development build.

```sh
cargo test --locked -p mdt-core -p mdt-net -p mdt-api --test community --test onboarding
```
