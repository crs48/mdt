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

## Monochrome social layout

Use only black, white, and neutral gray in application chrome. Keep backgrounds
white, primary actions black, secondary actions outlined, and separators subtle.
No tinted avatars, colored status accents, gradients, serif display fonts,
illustrations, or marketing sidebars. User-authored content and attached media
retain their original content.

Desktop uses a left navigation column, centered timeline, feed tabs, inline
composer, and compact post rows with an avatar gutter. Mobile uses a sticky page
header, fixed bottom navigation, and a black compose button above the safe area.
Use the existing functional reply/export/follow actions; do not add fake like or
repost controls solely to resemble another network.

## Interaction polish

The reference is the [Linear design conversation](https://www.youtube.com/watch?v=icRjQePEa_A),
particularly intentional defaults (02:36), keyboard-friendly pickers (10:23),
and immediate local interactions (14:56). Linear's
[UI redesign notes](https://linear.app/now/how-we-redesigned-the-linear-ui)
also emphasize reducing noise and testing complete views. Apply these principles
to MDT's social timeline; retain the familiar feed and monochrome appearance.

- The empty composer is compact. Focusing it reveals Markdown preview, attachments,
  and publishing. Draft text, reply context, attachments, and destinations survive
  tab navigation within the running app. Only draft **text** is persisted across
  app restarts; the save indicator says “Text saved” accordingly.
- The destination summary always names selected platforms when composing. Expand
  it to choose accounts. Validation issues and X's paid API notice remain visible
  even when those choices are collapsed. Do not silently enable crossposting.
- Quick actions opens with Command/Ctrl+K or the header button. Each opening starts
  fresh; typing filters actions, arrows move selection, Enter runs it, and Escape
  returns focus. This searches available actions, not network content.
- Command/Ctrl+Enter publishes from the composer. Wait for the signed local file
  to commit before showing success. Peer availability and remote crosspost results
  are separate. A cache refresh error must never imply that publication failed.
- Keep reply visible on post rows. The more menu contains export, follow/unfollow,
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
