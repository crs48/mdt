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
