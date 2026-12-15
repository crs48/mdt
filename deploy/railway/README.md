# MDT Community Tracker

Host one opt-in community on Railway. Authors choose which signed posts to submit.
The service verifies their signatures, records when it first saw each post and
serves a small public feed. Readers can subscribe from MDT by checking the
tracker's public key. One tracker supplies one observation toward a timestamp
quorum.

## Deploy

[![Deploy on Railway](https://railway.com/button.svg)](https://railway.com/new/template/9O4A66)

Choose a permanent `MDT_COMMUNITY` name such as `garden`. Use 1–63 lowercase
letters, digits or interior hyphens. Keep one replica and one private persistent
volume at `/data`. The template requests 2,000 MB of storage, subject to the
operator's plan. The first start creates a new witness key on that volume.
Use a separate volume and key for every independent operator.

The default profile serves signed public text with a separate author grant.
It does not crawl the network or store attachment files. It allows 60 writes
per minute, signs checkpoints at one-minute intervals and caps the log at
100,000 entries. These are admission limits. Disk, traffic and other Railway
charges depend on use.

| Optional variable | What it does |
| --- | --- |
| `MDT_COMMUNITY_DESCRIPTION` | Describe the community in its public listing. |
| `MDT_COMMUNITY_TAG=garden` | Require the exact word `#garden` for witness admission. |
| `MDT_COMMUNITY_AUTHORS` | Accept submissions only from these comma-separated MDT author IDs. |
| `MDT_WITNESS_ONLY=true` | Serve proofs and directory information without the public cache, media or viewer. |

Tag and author rules govern witness admission. General cache and discovery
APIs have separate policies. For a small proof-only service, choose
`MDT_WITNESS_ONLY=true` before the first deployment.

## Verify and share

1. Open `/ready` and `/v1/communities` on the generated HTTPS domain.
2. Check the community name and publish the full key through a channel your
   members already trust. Readers can then compare the key in MDT before
   subscribing. Each subscription is local and sharing a post is explicit.
3. Enable daily and weekly volume backups. Back up after the first start too.
   Limit access to backups because they include the private signing key.
4. Monitor `mdt_witness_entries` and `mdt_witness_capacity` at `/metrics`.
   A full log stops accepting new posts. Keep the slug and checkpoint interval
   fixed for the life of the log.

Never run two copies of a restored key. Reconcile the latest public checkpoint
before restarting a backup. If history is missing, rotate the key and ask
subscribers to verify it again. Independent operators must generate their own
keys. Two observations from a chosen set of three independent witnesses are
needed for a verified deadline.

## Verify the template package

The one-click deployment downloads the [Linux AMD64 release](https://github.com/crs48/mdt/releases/tag/community-c3a5ef3)
on first start. It caches the package on the volume and checks the pinned
SHA-256 on every start. The current digest is

```text
988aca3fd3a062a996dfbfc3bb7f9e38435085fbaa5e3d697cd20ebdb56818a0
```

Railway supplies the port automatically. Leave the template's public route
on port 8080. See [release and verification instructions](RELEASING.md).

## Build directly from the MDT repository

Select the [release branch](https://github.com/crs48/mdt/tree/release/mdt-tracker)
of `crs48/mdt` and the root Dockerfile. Set `MDT_TRACKER_CONFIG=/app/config/community.toml`,
`MDT_COMMUNITY` and `PORT=8787`. Mount the volume at `/data`, set the health
check to `/ready` and route a public domain to port 8787. Use a fresh volume.
The `official.toml` profile is reserved for upgrading the existing SQLite
archive at tracker.mdt.sh.

See [community subscriptions](https://github.com/crs48/mdt/blob/release/mdt-tracker/docs/TRACKER.md#community-trackers)
and [witness operation and recovery](https://github.com/crs48/mdt/blob/release/mdt-tracker/docs/WITNESSES.md).
