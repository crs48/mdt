# Substack imports and long-form posts

MDT can connect a Substack publication and copy its recent public feed, or import
an author's full export ZIP. Both produce ordinary signed `.mdt` files and
adjacent media. Imports remain private on this device until explicitly shared.

## Connect or import

In **Profile → Connected platforms → Substack**, enter the publication homepage
(`https://writer.substack.com` or a custom domain). Choose **Connect publication**
to fetch its public feed and import recent entries. **Refresh public feed** checks
for newly available entries. This does not provide Substack account authentication,
verify publication ownership, change Bluesky identity, or enable crossposting.

For complete history, request a ZIP from the publication's **Settings → Exports**,
then choose **Import full export ZIP**. The archive must contain `posts.csv` and
its corresponding `posts/<post_id>.html` files, optionally under one wrapper
directory. A publication URL is required to retain canonical source links. An
export can be imported without connecting the live feed first.

Substack documents [publication RSS feeds](https://support.substack.com/hc/en-us/articles/360038239391-Is-there-an-RSS-feed-for-my-publication)
and [post exports](https://support.substack.com/hc/en-us/articles/360037466012-How-do-I-export-my-posts).
Its [developer API description](https://substack.com/api-tos) covers public creator
and publication information; no supported post-history OAuth flow was identified
during implementation. MDT does not collect Substack passwords or session cookies.

```sh
mdt substack connect https://writer.substack.com
mdt substack import
mdt substack import --archive /path/export.zip --publication https://writer.substack.com
mdt substack disconnect
```

All commands emit the standard JSON envelope. Local RPC clients use:

```json
{"method":"substack_import","archive":"/absolute/path/export.zip","publication":"https://writer.substack.com"}
```

`substack_connect` takes `url` and an optional `import_history` boolean (default
true). `substack_disconnect` forgets the connection and retains imported files.
The connection appears in `settings.substack`, separately from verified provider
accounts. `verified_at` is never fabricated for a public publication.

## Content and provenance

- Title becomes a Markdown H1; subtitle is the next paragraph. Headings, lists,
  quotes, tables, code, emphasis and links are converted from HTML.
- Source metadata records `substack`, the publication origin, article slug,
  original URL and original timestamp. The local signing key attests to the
  imported copy; it is not evidence that Substack or its author signed that file.
- Images, direct audio/video sources, links marked for download and RSS enclosures
  are copied, hashed and referenced inline as `media/<hash>`. Export media may
  still be hosted remotely; keep the original publication available until import
  succeeds. Embedded players such as YouTube remain labeled external links.
- Subscriber/account CSVs and unpublished drafts are excluded. Paid articles
  present in the author's export are imported privately. No subscriber graph,
  email delivery, subscriptions, comments, likes or paywall is recreated.
- Scripts and interactive HTML are discarded. Unsafe network targets, archive
  paths, symlinks, duplicate ZIP paths and excessive input sizes are rejected.

A missing attachment fails that article rather than silently signing an incomplete
copy. Other articles can still import. Repeat the same import to retry; progress
reports imported articles/revisions, existing copies, failures, media and skipped
drafts. Cancellation is resumable. Provider access restrictions or local storage
limits can leave an import partial.

## Excerpts, revisions and withdrawals

RSS content may omit older posts or contain only a paid-post excerpt. MDT labels
feed copies accordingly. Repeated feed imports skip existing source slugs and
never overwrite full exported content.

A full export with changed text or media creates a **private revision** of the
existing import. An identical repeated export is a no-op. This also handles
feed-excerpt → full-article upgrades without another feed entry or public leakage.
If the original was already shared, the complete article remains private until
explicitly shared. Existing source provenance remains immutable across revisions.
Conflicting local revision branches require resolution before an export can
advance the history. Withdrawn roots stay withdrawn.

```mermaid
stateDiagram-v2
    [*] --> FeedCopy: Public RSS import
    [*] --> FullArticle: Author ZIP import
    FeedCopy --> FullArticle: Export adds a private revision
    FullArticle --> FullArticle: Repeated feed is ignored; identical export deduplicates
    FullArticle --> RevisedArticle: Changed export adds a private revision
    FeedCopy --> Withdrawn: Signed withdrawal
    FullArticle --> Withdrawn: Signed withdrawal
    RevisedArticle --> Withdrawn: Signed withdrawal
```

Deduplication uses publication origin plus article slug. Changing a custom domain
or slug may create a separate import; there is no claim of a stable authenticated
Substack account ID. Private publication grants and import bookkeeping remain in
the normal durable journal and survive rebuilding SQLite from files.

## Native long-form writing

Choose **Write an article** in an empty composer to start a title/subtitle Markdown
template. The title, subtitle and body remain editable in one Markdown document.
Agents can use `mdt post`, draft files, or the watched outbox. No new article-only
file format or proprietary editor state is required.

Long posts collapse in the feed with **Read full article**; the public post page
renders the full article. Verified image/media references render inline. Mermaid
and LaTeX continue to use the existing Markdown renderer.

Current bounds:

| Item | Limit |
| --- | --- |
| v2 Markdown body | 256 KiB |
| v2 attachments | 32 |
| Individual / combined media | 50 / 100 MiB |
| Signed file / TOML header | 300 / 16 KiB |
| Local blob cache / cached post data | 512 MiB each |
| Substack ZIP / cumulative expanded reads | 2 / 4 GiB |
| Export CSV / one HTML article / feed | 16 / 2 / 12 MiB |
| Feed entries / export rows | 200 / 100,000 |

JSON escaping and header size can make a document hit its file/wire bound before
the raw body bound. v1 native documents retain their 16 KiB / eight-attachment
limits. Existing signatures are unchanged; older clients need an update to accept
Substack provenance and the larger v2 bounds. Standard Markdown readers can read
the article text and adjacent media as usual.

## Validation

Implemented checks cover synthetic public/paid exports, inline media, failed-file
retries, excerpt upgrades, private revisions, withdrawals, archive path/size
limits, and index rebuilding. A captured current public feed from On Substack
converted all 20 entries with 105 media references. `scripts/check-substack-cli.py`
exercises a running daemon through the real CLI/RPC, file export and recovery.
The 32-attachment bundle and long-form QUIC replication have regression tests.

Direct live feed requests from the rebuilt CLI timed out in this development
environment, although curl reached the same feed. A signed-in author's current
export and physical mobile devices were not available for validation. The RSS
connection is implemented, but that live end-to-end check remains outstanding.
