# Morning

Open **Feed → Morning → Customize** to change reply weights, add full MDT tags, adjust the author cap and group size, and compare the first group before applying. **Preview undo** restores the previous plan as a draft. In **Vibe → Edit Morning**, try “give replies minus two points and limit each author to three posts per group.” A supported response opens the same comparison. The model receives the active plan alongside the normal Vibe context for the selected provider. Choose **Apply changes** to save the comparison.

With [agent proposals](../docs/CLI.md#mcp) enabled, an agent can call `read_morning` to read the active plan and revision. It can then call `propose_morning` with that revision as `base` and the replacement JSON text as `plan`. You can approve or reject the change in MDT. If you edited Morning in the meantime, the agent must start from the updated revision.

## Compose outside MDT

Run the [example](morning.clj) with Babashka from the repository root.

```sh
bb -cp algorithms algorithms/morning.clj
```

Paste the output into **Customize → Advanced**. To check the shipped example, pipe the command into `diff - algorithms/morning.edn`. The [library](mdt/feed.clj) contains ordinary Clojure functions. The editor also shows the equivalent threaded expression for the current draft. Its generated expression assumes the same `feed` namespace alias.

The interchange format uses the intersection of EDN vectors and JSON arrays. Use commas and double-quoted strings. The app reads data only. Run trusted Clojure source externally. The example compiles to this value.

```edn
[1,"following",1000,[["boost","reply",-1],["boost","crs.land/o/music",2],["per-author",2],["take",20]]]
```

- Choose 1–1,000 newest eligible Following posts per window, including your own. Use `reply`, `reciprocal`, or a fully qualified tag without the leading hash as a signal.
- Add `["boost","reciprocal",3]` to give three points to each post by someone you’ve exchanged public replies with. You must have replied directly to them and they must have replied directly to you. Morning checks the local history available when the edition opened, including exchanges outside the ranked window. Only visible, current versions count toward the exchange. Morning ignores private imports, circle conversations, blocked authors and withdrawn posts when identifying conversation partners.
- Each matching boost adds −100 to 100 points, starting from zero. Higher scores come first, followed by the existing descending timestamp and document ID order.
- An optional per-author cap and a required final take each accept 1–100. The cap resets each group. Overflow moves to later groups. An author can fill fewer than twenty slots even when more posts are available.
- The next window begins before the oldest scanned source key. Rank is local to a window. Newly ingested history waits for refresh. Changes in membership can affect unopened windows. Current visibility is checked again when reading cached IDs.

## Runtime and limits

SQLite holds a disposable ranked head. Relevant writes invalidate it in the same transaction. The next read or foreground check rebuilds the bounded window. Morning checks every five seconds while visible and on focus. Opening an edition pins its order so new arrivals can be reviewed before refreshing. Refresh uses existing discovery settings. Window handles expire after an hour of inactivity or eviction from the 32-window cache. Refresh to start a new session. The journal-backed settings retain the active plan and one previous version across restarts.

Run `cargo test -p mdt-algo -p mdt-core` and, after building the app, `node tests/desktop/morning.cjs` with the same Playwright dependencies as the workspace tests. The browser fixture simulates Tauri and a CLI model. For the synthetic scale experiment run:

```sh
cargo test -p mdt-core --lib synthetic_history -- --ignored --nocapture
```

The benchmark queries and ranks the newest 1,000 entries from an in-memory SQLite projection with one eligible author. It excludes signature verification, disk reads, sync, rendering and model latency. Production quotas still apply. Sparse follows, mixed media, concurrent subscriptions, signed package distribution and in-app source evaluation remain follow-up work.
