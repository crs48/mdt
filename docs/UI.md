# MDT UI conventions

Use Vercel UI SDK React components for interactive controls and Tailwind CSS for
styling. Follow shadcn's semantic token convention (`background`, `foreground`,
`primary`, `muted`, `border`, `input`, `ring`, and `radius`); this is not a second
component behavior library. MDT retains its MIT license. UI SDK dependencies retain
their Apache-2.0 license.

```mermaid
flowchart LR
  React[MDT React views] --> SDK[UI SDK behavior and accessibility]
  React --> Theme[Tailwind and semantic tokens]
  React --> IPC[Tauri commands]
  IPC --> Rust[Local Rust core and peer transport]
```

- Import SDK components through their individual entries. Small local wrappers in
  `apps/desktop/src/components` apply MDT's presentation conventions.
- Return promises from asynchronous button handlers so the SDK exposes pending
  state and guards repeated activation. Keep labels stable during work.
- Use SDK fields, labels, and descriptions for inputs; name icon-only navigation.
- Use Tabs for related panels and SegmentedControl for feed filtering. Preserve the
  editor panel while previewing. Keep expensive Markdown and Mermaid imports lazy.
- Use SDK notifications. Errors stay until dismissed; routine success messages
  expire. Never depend on a color alone to describe state.
- Native open/save dialogs remain native. File bytes are streamed by Rust, not read
  into JavaScript by browser file inputs. Markdown links and media are content.
- SDK's internal CSS layer precedes Tailwind; MDT component styles live in the
  components layer so utilities can override them. Respect reduced motion.

The SDK is pinned to `0.1.0-beta.17`. Upgrade core and React together and recheck
native WebKit behavior, keyboard navigation, notifications, and disabled actions.

## Social workspace

The desktop client uses a charcoal navigation rail, a brighter reading surface,
small marks derived from author signing keys, and indigo for primary actions and focus. Keep post text
and media prominent. The mobile layout moves navigation and compose to the
bottom. The standalone web reader keeps its own theme.

Follow Linear’s [2026 refresh](https://linear.app/now/behind-the-latest-design-refresh)
for compact tabs, consistent header actions and restrained separators. The
[peek interaction](https://linear.app/docs/custom-views) opens a conversation
with Space. The [search shortcut](https://linear.app/docs/search) filters loaded
posts and authors locally. Loading another page extends the set of matches.

| Shortcut | Action |
| --- | --- |
| C | Start or resume a draft |
| / | Search the loaded feed |
| J / K | Select the next or previous post |
| Space | Peek at the selected conversation |
| R | Reply to the selected post |
| L | Like publicly or withdraw your like |
| Q | Quote a post with commentary |
| B | Toggle a local bookmark |
| D | Switch between reading and compact views |
| ↑ / ↓ then Enter | Select and open a search result |
| Command/Ctrl + K | Open quick actions |
| Command/Ctrl + Enter | Publish from the composer |
| ? | Show keyboard help |
| Escape | Dismiss the current overlay or search |

Search supports `from:mira`, `via:bluesky`, `has:link`, `has:media` and
`is:reply`. Combine these with a phrase. Search and Saved are limited to
loaded posts in the current feed. Bookmarks stay on this device per identity.
Escape restores the filters and reading position from before search.

## Profiles

Select a byline, an author mark or a person in **People** to open their
profile. **Overview** brings together their showcase, featured answers
and recent writing. **Posts** also includes replies. Open a question to
read the discussion or add your answer.

On your own page, choose **Edit profile** to pick a landscape, introduce
yourself, share what you're doing now and add a website and up to eight
interests. Choose up to three of your public posts for the showcase.
Give each a short introduction and arrange them in reading order.
**Publish profile** signs a public update. Earlier versions can remain
available to readers.

Your follows stay private by default. You can review and share a snapshot
of the accounts you follow. To update that list, publish a new snapshot.
**Followers** includes people whose shared lists have synced here.
**Mutuals** shows accounts you both follow on another person's page and
people who follow you back on your own page.

Open **Compare** on someone else's page to see shared interests, interests
unique to each person and answers to the same questions. Filter choice
answers by agreement or difference. Written answers appear side by side
so you can decide how they relate. **Answer this too** takes you to a
question the other person has answered.

### Private interests

On your profile, open **Interests** to see what comes up in your own writing
and what you engage with. Expand a topic to inspect its sources, compare the
last two 30-day periods, rename it or hide it from recommendations. Restore
hidden topics under **Hidden**. Choose **Review on profile** to put selected
names in a draft. Only **Publish profile** shares them.

Reading history starts off. When enabled, a conversation or reading pane
must stay in focus for five seconds to count. Scrolling through the feed
doesn't qualify. **Clear reads** forgets those visits and leaves tracking on.
Turning tracking off also clears the saved reads.

**Compare** shows related declared interests separately from exact matches.
**Posts for you** ranks the other person's public writing using your public
and private topics. In Explore and Morning, open **Interest picks** to try
the same ranking on the first 128 loaded posts. Choose one topic or use all
of them. This optional view leaves the feed order and saved recipe intact.
See [interest files](FILES.md#interest-files) for storage and sampling details.

## Network

The map and **People** list show accounts you follow and matches from discovery.
Search by name, platform handle or public key. Search and the **Following**,
**New** and **Waiting** filters update both views. Use the arrows on the map
to browse more than six people.

- Hover or focus a person to check their status. A green line records a past
  sync. The person may be offline now. An amber line means a first sync is
  pending or the account needs fresh verification.
- Select someone to check the linked account, copy their public key, follow
  them or view their posts. If a friend sends a peer ticket, use **Connect
  peer** to sync directly. A successful sync updates an existing match even
  when automatic discovery is paused.
- **Find people** checks connected accounts. **Discovery settings** controls
  automatic follows, public caching and Bluesky backup. The status beside
  **Your network** describes discovery.
- **Invite friends** shows available invitations, requests and community
  details. Offline invitations use the recipient’s public membership key.
- **Sharing** shows seeding status and your all-time share ratio. Choose
  **Sharing settings** to see current limits or **View live transfers** to
  inspect individual uploads and downloads.

## Transfers and background resources

Choose **Transfers** in the sidebar, or search for “ratio” with Command/Ctrl + K.
Opening this view in local mode reads the last checkpoint without starting peer
networking. **Network** still manages discovery and direct connections.

- The graph reports bytes exchanged in each full second of the current peer
  session. Hover, tap or use the arrow keys to inspect a sample. Switch between
  the last minute and the last five minutes. **Freeze view** stops display
  updates while transfers continue.
- Choose a peer label to isolate that device’s recent traffic. The list shows
  active transfers and up to 50 that ended. Peer labels are temporary. A peer
  may relay another author’s work.
- **Content** shows the signed public name, filename or post excerpt when
  available. Hover, focus or tap it to read more or see a local image or video
  frame in a supported format. A download must finish verification first. Previews never request a
  file from a peer or open a link. The history stays in memory for this session.
- The all-time share ratio divides uploads by verified downloads. It appears
  after the first peer download. Live media counters can include partial files.
  [Peer selection](PEER_SELECTION.md) explains the separate smoothed ratio and
  the data excluded from the counters.

On desktop, open **Network → Sharing → Background** or **Transfers → Background**.
The default keeps the normal
sharing policy and automatic discovery schedule. **Data saver** fills in the
values below. Choose **Save settings** to apply them to this profile. You can
change each option separately or use **Restore defaults** and save again.

| Setting | Data saver | When it applies |
| --- | --- | --- |
| Automatic sync | Five minutes between checks | While the main window is unfocused. Existing checks can finish. Manual actions and imports still run. |
| Peer upload budget | 256 KiB per minute, up to 1 MiB at once | While unfocused. Large files may have to wait. Returning to the app restores the usual limits without adding a fresh burst. |
| Incoming connections | One | While unfocused. Excess upload connections close when the limit drops. |
| Release offscreen feed previews | On | While hidden. MDT unloads rendered content outside the viewport and restores it on return. Media players, open embeds and drafts stay mounted. |

The upload budget controls how fast available capacity replenishes. Individual
uploads can be faster. Connection and preview settings reduce memory demand
without imposing a process-wide RAM ceiling. Tighter sharing limits still win.
Phones retain their existing power, network and foreground requirements.

## Threads, sharing and media

Choose **Add another post** to compose up to 25 linked posts. Each part has its
own Markdown, preview and attachments. The chain commits together on this device.
A peer may receive the individual files in a different order. Open a post to see
its author’s continuation, direct replies and quotes. Select a branch to read it.
**Activity** lists up to 100 recent public interactions with your posts from the
local library. A display name can change. Check the signing key in post details.

The heart publishes a signed like. The two arrows open Repost, Quote, Bookmark publicly and Copy
MDT link. Pasting that link into search finds the exact post among loaded results.
The bookmark button and B toggle a private device save under the active identity’s public key.
The number beside the icon counts only explicit signed public bookmarks known to this device.
Use the two arrows to publish or withdraw one. Withdrawal cannot erase copies already shared.
Use `is:bookmark`, `is:like`, `is:quote`, `is:repost`, `is:reply`, `has:image`, `has:video`,
`has:audio` or `has:file` to filter the loaded feed.

Select an image to enlarge it. Escape closes the enlarged view first. Audio
and video use native controls and depend on available codecs. Other files
can be saved once received. Refresh after a peer transfers missing files.
Limits are 32 files per post, 50 MiB per file and 100 MiB total per post.

A thread or quote is public on MDT only. Single posts keep their existing
crossposting options. Extra thread parts, quote drafts, attachments and reply
drafts live in the current session. The standalone draft retains its text,
layout and link choices across restarts.

### Writing and reading rich posts

Rich text is the starting mode. Use the toolbar or keyboard shortcuts to
format text. Switch to Markdown for source editing. Extended syntax such as
tables and task lists stays in source mode to preserve it. Preview shows the
rendered post. Choose a layout per part. Custom accepts a name such as
`example.org/essay` and a built-in presentation style.

After attaching files, put the cursor in the text and choose a file under
**Insert here**. Unplaced files appear below the text. The feed initially
shows one media item or rich card. **Show more** expands the rest, including
the quoted post's media. The conversation shows the full post.

The composer selects the first web link for a rich preview. Check or uncheck
individual URLs to choose up to 12 distinct cards per part. Preparing an HTTPS
preview sends a request from the author's device to the site and may fetch its
icon and image. It can happen before publishing. An unavailable preview falls
back to the URL. Large posts may omit images or card data to fit the body limit.

Scrolling through the feed uses the signed snapshot. **Load YouTube**, **Load
Spotify**, **Load Vimeo** and **Load X post** contact the indicated provider in
a sandboxed frame. **Close** removes the frame. The original link remains
available if playback is restricted or the provider declines to embed.

## Interaction polish

The reference is the [Linear design conversation](https://www.youtube.com/watch?v=icRjQePEa_A),
particularly intentional defaults (02:36), keyboard-friendly pickers (10:23),
and immediate local interactions (14:56). Linear's
[UI redesign notes](https://linear.app/now/how-we-redesigned-the-linear-ui)
also emphasize reducing noise and testing complete views. Apply these principles
to MDT's social timeline.

- New post opens a dialog with Markdown preview, attachments,
  and publishing. Draft text, reply context, attachments, and destinations survive
  tab navigation within the running app. Each reply has its own session draft. Only the
  standalone post’s text persists across app restarts.
- The destination summary always names selected platforms when composing. Expand
  it to choose accounts. Validation issues and X's paid API notice remain visible
  even when those choices are collapsed. Do not silently enable crossposting.
- Quick actions opens with Command/Ctrl+K or the header button. Each opening starts
  fresh; typing filters actions, arrows move selection, Enter runs it, and Escape
  returns focus. This searches available actions, not network content.
- Command/Ctrl+Enter publishes from the composer. Wait for the signed local file
  to commit before showing success. Peer availability and remote crosspost results
  are separate. A cache refresh error must never imply that publication failed.
- Reveal reply on hover or keyboard focus. Keep it visible on touch screens. The more menu contains export, follow/unfollow,
  and details/history, including revisions and withdrawals. Signatures prove the
  signing key, not identity or factual truth; retain that explanation in details.
- Returning to a tab restores its scroll position. Older posts append without
  replacing earlier pages. Heavy Markdown rendering stays lazy, with a wrapped,
  readable text fallback while it loads.
- Discovery settings and direct peer tickets expand on demand. Keep sharing
  status and the selected discovery defaults visible. Mobile sharing restrictions
  still apply regardless of how a view is arranged.
- Use motion only to clarify a transition, with reduced-motion support. Do not
  delay routine interactions for decorative effects.

```mermaid
flowchart LR
  Read[Read the feed] --> Focus[Focus composer]
  Focus --> Write[Write and choose destinations]
  Write --> Commit[Sign and save MDT file]
  Commit --> Show[Show confirmed local post]
  Commit --> Deliver[Deliver to selected accounts]
  Deliver --> Receipt[Show each delivery result]
  Read --> Actions[Quick actions or post menu]
  Actions --> Context[Open details without losing context]
```

### Verification — November 27, 2026

- [x] TypeScript check and production frontend build.
- [x] Chromium: compact/expanded composer, palette filtering and arrow navigation,
  Escape focus restoration, and direct typing after the New post command.
- [x] Chromium: text survives tab navigation; feed scroll restores; pagination
  appends 12 older posts to 12 existing posts.
- [x] Chromium: repeated publish shortcuts create one request; confirmed posts
  remain visible if refresh fails; failed publication preserves saved draft text.
- [x] Chromium: selected crosspost destinations, X cost notice, and validation
  errors remain visible when settings are collapsed; invalid destinations block
  publication.
- [x] Chromium: no horizontal overflow at 320, 390, 768, or 1280 pixels; reduced
  motion disables the palette animation.
- [x] WebKit: keyboard opening, filtering, navigation, dismissal, and editor focus;
  mobile post menus and palette fit 390px width and a 440px-high viewport.
- [x] Post details still expose signing-key information, history, edit, and
  withdrawal controls.

Browser checks use sample posts and mocked native commands; they do not publish
real social posts or prove end-to-end provider delivery. Native phone keyboard,
touch, accessibility-service, and device lifecycle checks remain necessary.

## Power user walkthrough

Use `output/MDT-power-preview.mp4` for the 60-second desktop walkthrough. The
sample data and simulated provider responses exercise the production frontend
without sending public posts. The first 20 seconds cover saving, scanning and
replying. The next 20 cover Markdown preview and the Bluesky destination. The
last 20 cover quick actions, local search, keyboard help and conversation peek.

The [Community Archive](https://www.community-archive.org/docs) and
[Bear Liu’s review of Linear](https://newsletter.bearliu.com/p/linear) informed
the emphasis on finding past writing and learning shortcuts during ordinary use.
The references for motion included the transcript of the design conversation
above. The comparison is a design judgment on these flows.

### Iteration log

| Pass | Change and observed outcome |
| --- | --- |
| 1 | Separate reply drafts by parent. Switching to a new post and back retained each text. |
| 2 | Keep the conversation after replying. Following retained its loaded rows. |
| 3 | Unify keyboard selection. Enter opened the chosen result and Write restored typing. |
| 4 | Scope matches and show surrounding text. Exiting search revealed a 295 px position error. |
| 5 | Clear search state together. The return test recovered its prior position. Rechecked type and icon hierarchy with Inter and Lucide. |
| 6 | Give authors stable marks and simplify reply metadata. Saving and filtering isolated the selected post. |
| 7 | Add 44 px compact rows. Toggling density retained the selected post in a short feed. |
| 8 | Connect nested messages and animate conversation entry and exit with Motion. Dismissal returned to the active row. |
| 9 | Expose the destination and projected text. Checked the separate-post warning for replies. |
| 10 | Add plain-text copy to Preview. Fast activation exposed a race with lazy rendering. |
| 11 | Reuse rendered content for copy. Checked clipboard text and combined search operators. |
| 12 | Delay the first shortcut tip and show adjacent tips immediately. Checked sequential hover. |
| 13 | Move mobile compose into navigation. Checked overflow from 320 to 1440 px. |
| 14 | Remove inaccurate row height estimates. In a 100-post feed row 77 returned to y=376.95 and moved to y=377 in compact mode. |
| 15 | Stabilize destination validation. Publish previously moved 60 px while typing and stayed at y=528 in the two-account check. |
| 16 | Reveal the match inside long posts. Verified highlighted text, continued typing after pagination and row focus on return. |
| 17 | Move search focus to the mounted input. Added a regression for typing immediately after choosing Search posts with Enter. |
| 18 | After recording, restore a separate selection range for each draft. Reopening a reply now preserves the insertion point inside existing text. |

Run the Chromium regression in `tests/desktop/workspace.cjs` after a production
build. Check native keyboard behavior and live provider delivery separately.

### Write together

BlockNote powers the rich editor. Type / for headings, lists, checklists,
quotes and code. Choose **Write together** on a standalone MDT draft, then
**Copy invite link**. The browser guest chooses a public display name.
The link grants read and edit access to anyone who has it. Use a private
channel to send it. Keep the host composer open until publication.

Only the text and inline attachment references are shared live. The host
controls local attachment bytes, layout, preview fetching and publication.
When starting a session the host's existing link choices are retained.
New guest links need explicit preview selection by the host. Extra thread
parts, replies, crossposts and extended source-only Markdown use solo editing.

Open **Line credits** to review attribution before signing. Edits in transit
can miss the final lock. Wait for both sides to show Live. A change already
accepted by the tracker will block a stale publish and prompt another review.
After publication everyone can read the credits. Names are self-reported,
and the host signs the final result. Ending a session without publishing
returns to the solo composer. The local text draft can survive a restart,
but the live invitation and attribution history do not resume automatically.

### Tags and People

The desktop rail shows up to eight tags by local post count, then eight people by
recent two-way reply activity, with recent authors and followed accounts filling
empty places. Select either section heading or use Quick actions to search the
full directory, including posts outside the loaded page. Enter opens the first
match. Escape clears the feed filter. Selecting a tag and starting an empty post
prefills its name. Existing drafts keep their text.

Use a standalone hashtag such as `#crs.land/o/builders`. The namespace is the
owner's Bluesky handle. Connect Bluesky to create tags or generate invitations
in Tags. Choose Myself for your own alerts. To invite a friend, choose their
MDT identity and share the signed invitation privately. The recipient can paste
it under Accept an invitation, check the sender's signing key and accept.
The bell marks tags with alerts in Activity. Mute removes the local invitation.

Tagged content is public. Anyone can use a tag. Browsing a tag does not enable
alerts. A signature verifies the issuing key and recipient, without independently
proving the issuer owns the handle. Tag alerts are local Activity entries, not
push messages. Replies and other direct interactions retain their normal alerts.

### Desktop notifications

Open **Settings → Notifications** from the sidebar or choose **Customize** in Activity.
Turn on **Desktop notifications**, then choose **Send test**.
If a banner is missing, check the system notification settings for MDT and any active focus mode.
Keep the app running or minimized and enable peer sync in Network for automatic updates.

After sync, MDT checks locally for new replies, likes, quotes, reposts and public bookmarks on
your posts every 15 seconds. By default the bell marks new activity while MDT is focused. Away from
MDT, the desktop receives grouped counts without names or post text. Clicking a supported
system banner opens Activity. Enabling alerts skips existing history. Disabling them skips
activity received while off. This preference stays in the local profile index.

There is no push registration or separate notification service. A peer has to deliver the
activity first. Quitting stops delivery until MDT runs again. This setting is desktop-only.

Preferences save automatically on this device. Pick **Everything**, **Conversations** or
**Bell only**, then adjust each event type. Conversations sends banners for replies and quotes,
marks likes and reposts on the bell, and skips public bookmark alerts. Turning off an event
leaves it in Activity. The following filter applies to both banners and the bell.

Banners can be enabled while using MDT, reduced to a generic message, paused for 15 minutes
to 24 hours, or muted during daily quiet hours in the device’s time zone. A schedule can span
midnight. Matching start and end times silence banners all day. Pauses and quiet hours keep
the bell active and never replay silenced banners. Send test bypasses these schedules.
