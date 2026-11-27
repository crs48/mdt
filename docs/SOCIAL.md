# Social login and history import

The desktop app and `mdt` CLI use `crates/mdt-social`. Open **Your profile → Connected platforms**, or use the commands below. Sign-in runs in the system browser and imports available history automatically after success. Cancelling sign-in or pausing an import preserves local posts. The app remains usable during provider operations.

## Bluesky

Enter the full handle, such as `alice.bsky.social` or a custom domain. MDT resolves the DID, verifies the handle in both directions, and discovers the account's PDS. Jacquard OAuth 0.12.2 handles PAR, PKCE, DPoP, and callback issuer/account validation. The current desktop prototype uses AT Protocol's localhost development-client metadata and an ephemeral `127.0.0.1` callback port. A distributable mobile/production client needs hosted client metadata and platform return handling; those are not deployed.

The requested scope is `atproto` (identity only). MDT retains the verified public identity, then discards/revokes the temporary OAuth session. Import uses the PDS's public `com.atproto.repo.listRecords` endpoint for `app.bsky.feed.post`, following its cursor to current records. No Bluesky write token is retained. Reconnect with appropriate permissions when future cross-posting is implemented. This does not recover deleted posts or import someone else's reposts as authored posts. [OAuth specification](https://atproto.com/specs/oauth), [listRecords](https://docs.bsky.app/docs/api/com-atproto-repo-list-records).

```sh
mdt login bluesky --handle alice.bsky.social
mdt login bluesky --handle alice.bsky.social --no-import
mdt import-history bluesky
mdt import-history bluesky --restart
mdt resolve alice.bsky.social
```

## Twitter / X

In the X Developer Console, enable OAuth 2.0 for a **Native App** (public client) and register this exact callback:

```text
http://127.0.0.1:34817/oauth/callback
```

Paste the public Client ID into MDT; no client secret belongs in the app. Distributors may set `MDT_X_CLIENT_ID` at Rust compile time. The flow requests `tweet.read users.read offline.access`, uses S256 PKCE and random state, and obtains the numeric account ID from `/2/users/me`. Tokens live in the OS credential store (Keychain on macOS); access tokens refresh when needed. No X application registration or API purchase is performed by the code. [X OAuth documentation](https://docs.x.com/fundamentals/authentication/oauth-2-0/authorization-code).

```sh
mdt login x --client-id YOUR_PUBLIC_CLIENT_ID
mdt import-history x
mdt import-history x --restart
mdt accounts
mdt logout x
```

The timeline API requires API access and returns up to 3,200 recent posts. It includes the account's replies and quote references, excluding reposts. Rate limits, denied access, and errors pause the job with its cursor saved; completion means the end of the **available timeline**, not a claim that all historical tweets were retrieved. [X timelines](https://docs.x.com/x-api/posts/timelines/introduction).

For older history, download the complete archive from X and choose **Import X archive ZIP**:

```sh
mdt import-x-archive /path/to/twitter-archive.zip
```

The importer reads `data/account.js`, `data/tweet.js` or `tweets.js` / `tweets-partN.js`, and referenced `tweet_media` files. It ignores unrelated private archive buckets. Data assignments are parsed as JSON, never run. An archive alone does not establish account ownership; if an X account is connected, its numeric ID must match the archive. Repeat the same ZIP to resume or retry without duplicates. Disconnect removes local credentials/account linkage; it does not delete history or remotely revoke every provider grant.

## Import behavior

```mermaid
flowchart TD
  Login[Browser sign-in] --> Identity[Verify provider account ID]
  Identity --> Pages[Fetch history page]
  Archive[Read archive JSON] --> Normalize[Normalize text and provenance]
  Pages --> Normalize
  Normalize --> Dedupe{Source ID already saved?}
  Dedupe -->|Yes| Skip[Count duplicate]
  Dedupe -->|No| Media[Download or stream every attachment]
  Media -->|Valid size and hash| Commit[Sign local import and commit atomically]
  Media -->|Missing or oversized| Retry[Report failure; keep page retryable]
  Commit --> Local[Local history; not advertised to peers]
```

- Source timestamps determine feed chronology. Replies and quotes link to original posts rather than inventing MDT reply IDs. Text is escaped before Markdown conversion; Bluesky UTF-8 facets preserve mention DIDs and links. X mentions become [legacy aliases](IDENTITY.md).
- Original media bytes are retained. Bluesky blob CIDs are checked against SHA-256; X/ZIP bytes get content hashes in the signed local manifest. Missing media prevents committing that post while other posts continue.
- `(platform, numeric X account / Bluesky DID, source post ID)` is the deduplication key across API and archive imports. Resuming retries the first failed page; already stored posts are skipped. Progress counts describe the current run.
- Current limits: 1,000 pages per run (resume afterward), 12 MiB provider JSON, eight attachments, 50 MiB each / 100 MiB per post; core profile quotas still apply. ZIPs are limited to 2 GiB, 100,000 entries, 64 MiB per tweet JSON file / 128 MiB combined. Exceeding a limit is reported, not silently presented as complete history.
- Pausing during a file download restarts that file on resume. Very large histories, unsupported media, changed archive layouts, and deleted/unavailable provider content may remain partial. A complete ZIP must contain the referenced media.
- CLI provider progress is JSON on stderr; final structured output is JSON on stdout. `Ctrl-C` cancels the current provider operation. The desktop app and CLI cannot open the same profile concurrently.

## Validation status

Automated tests cover loopback callback state/cancellation, archive parsing and media, missing-file retry, deduplication, original dates, Unicode facets, private-history behavior, mention rules, and legacy aliases. Native browser consent, actual provider token refresh, and full live account import must still be verified with the user's accounts. X requires the registered Client ID. This checkout has not established those live results.

Project source remains MIT licensed. Jacquard dependencies retain their MPL-2.0 license and are used unmodified; other dependencies retain their respective licenses.


## Followers and following

Sign-in now imports relationships after history. Both directions use stable account IDs (Bluesky DIDs or X numeric IDs), with public handles retained for presentation and X aliases for legacy lookup. The local SQLite graph checkpoints each provider page atomically, merges mutual relationships, resumes incomplete imports, and prunes stale relationships only after a complete refresh. Limits are 1,000 pages per direction/run and 200,000 local relationships; hitting a limit is reported as incomplete. Provider errors and partial pages do not advance the saved cursor.

Use the Profile connection controls or `mdt import-connections bluesky` / `mdt import-connections x`; append `--restart` to refresh. `mdt connections bluesky --account DID --limit 50` pages through saved relationships. These imports work through the running app's local agent connection. X requires `follows.read`; existing connections must sign in again to grant it. Only `id`, `name`, and `username` are requested from X. No email or phone data is requested or persisted in this graph.

The Bluesky public `getFollows` and `getFollowers` endpoints were checked live against a public account. Real-account OAuth and X relationship access still require the user's provider configuration. Tracker matching, automatic peer downloads, and join notifications remain pending verified tracker identity bindings. A locally authenticated association is not a portable ownership proof, and a deterministic handle hash must never be accepted as one.

Sources: [Bluesky getFollows lexicon](https://github.com/bluesky-social/atproto/blob/main/lexicons/app/bsky/graph/getFollows.json), [X following API and permissions](https://docs.x.com/x-api/users/get-following), [X followers API](https://docs.x.com/x-api/users/get-followers).
