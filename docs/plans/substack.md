# Substack and long-form Markdown

- [x] Research supported publication feeds and author exports; distinguish connection from verified account login.
- [x] Extend bounded v2 Markdown/attachment support for articles while preserving existing signatures and v1 limits.
- [x] Add safe RSS and export ZIP import with provenance, local media, cancellation and deduplication.
- [x] Expose publication connection/import through the app, CLI and agent API.
- [x] Add article composition/reading and inline verified media in the monochrome UI.
- [x] Test full-history imports, feed previews, unsafe archives/URLs, retries, rebuilds and long-form transport.
- [x] Build desktop/web, document provider limitations and commit the completed work.

Substack's documented routes are [RSS](https://support.substack.com/hc/en-us/articles/360038239391-Is-there-an-RSS-feed-for-my-publication) and [publication exports](https://support.substack.com/hc/en-us/articles/360037466012-How-do-I-export-my-posts). Its [developer API terms](https://substack.com/api-tos) describe public creator/profile information; no supported post-history OAuth flow was identified. Connecting a publication must not claim verified ownership or change canonical Bluesky identity. RSS may contain excerpts; exporting the publication is the complete-history path. Subscriber data is excluded.

```mermaid
flowchart LR
    Feed[Public publication feed] --> Convert[Bounded HTML to Markdown]
    Export[Author export ZIP] --> Convert
    Convert --> Media[Copy media and hash bytes]
    Media --> File[Signed local MDT file]
    File --> Cache[Rebuildable index]
    File --> Share[Explicit share to peers]
```

## Validation completed

- Full all-feature core/social/API/network/tracker/vibe Rust suite passed.
- Targeted follow-up tests passed after bundle-limit and cancellation refinements.
- Workspace/all-target/all-feature Clippy passed with warnings denied.
- Actual CLI + running daemon Substack import/export/retry/private-query/rebuild smoke test passed.
- Existing agent CLI smoke and Rust-to-browser signature checks (including a long article) passed.
- TypeScript, web release build and native debug app bundle passed; iOS simulator target compiled.
- Playwright checked a signed synthetic article at 1280px and 390px: inline media, Mermaid, LaTeX and browser signature verification; no horizontal overflow. Heading spacing/contrast fixes were checked visually.
- Current On Substack RSS: 20/20 articles converted, 105 media references. Direct live Rust HTTP connection timed out while curl succeeded; account-specific live import remains unverified. No user's Substack account/export was supplied, and physical mobile devices were not tested.

Logs are retained locally under `.local/substack/`; browser artifacts are under
`output/playwright/`. Both directories are ignored. No imported content was
published to an external network or social platform.
