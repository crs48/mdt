# MDT landing page

The public site at <https://mdt.sh> is an Astro static build with Tailwind CSS and a small React/shadcn tabs island. The application repository remains private; GitHub Pages publishes only `apps/landing/dist`.

```sh
pnpm --dir apps/landing install --frozen-lockfile
pnpm --dir apps/landing dev
pnpm --dir apps/landing check
pnpm --dir apps/landing build
```

Node 24 is required. This app has its own lockfile so the desktop dependency graph stays independent. `SITE_URL` and `BASE_PATH` come from GitHub Pages configuration in CI and default to `https://mdt.sh` and `/` locally.

## Content

- `src/pages/index.astro`: value proposition, download, and FAQ.
- `src/components/ThreadDemo.tsx`: one conversation shown as posts or files.
- `src/data/thread.json`: three genuine signed v2 MDT files, made with disposable identities.
- `public/examples/`: full files and a ZIP containing their canonical library paths. No private keys are included.
- `src/pages/format.astro`: concise guide to the implemented format.
- `src/data/download.json`: version, exact filename, byte count, and SHA-256 of the Mac preview.

The demo abbreviates long identifiers only on screen. Clipboard and download actions contain the full verifiable file. It works without fetching data from the tracker. No analytics, cookies, external fonts, or live account data are needed.

## Publishing

```mermaid
flowchart LR
  Source[Private GitHub source] --> Build[Astro build]
  Release[One private release asset] --> Verify[Verify SHA-256 and size]
  Verify --> Build
  Build --> Pages[Public GitHub Pages]
  Pages --> Site[mdt.sh landing and downloads]
  Client[MDT clients] --> Tracker[tracker.mdt.sh on Railway]
```

`.github/workflows/pages.yml` builds on landing-page changes on `main`, or manual dispatch. The Pages source must be **GitHub Actions**. GitHub's configured custom domain determines the build base path.

The preview ZIP is deliberately public, although its release and source repository are private. `scripts/prepare-download.mjs` uses the workflow's read-only repository token to fetch only the manifest's exact release asset. A mismatched checksum or length fails deployment. ZIPs are ignored by Git; the generated checksums file is public.

For a new preview:

1. Build and validate the application from a committed revision. Run `pnpm tauri build --bundles app --config apps/desktop/src-tauri/tauri.conf.json` on an Apple silicon Mac.
2. Sign and verify the **whole app bundle**. For an explicitly unnotarized development preview, use `codesign --force --deep --sign - target/release/bundle/macos/MDT.app` and `codesign --verify --deep --strict target/release/bundle/macos/MDT.app`. Production distribution needs Developer ID signing and notarization.
3. Smoke-test startup with `MDT_PROFILE` pointing at a disposable directory, and inspect that the package contains only the app, license, and installation notes. Never package a personal profile.
4. ZIP the bundle with `ditto`, upload that exact asset to a private prerelease, then update the manifest with its SHA-256 and byte count.
5. Run `node apps/landing/scripts/prepare-download.mjs`, check/build, commit, push, and verify the successful Pages deployment and public download checksum.

## Domains and rollback

The Vercel DNS zone for `mdt.sh` belongs to `chris-smothers-projects`. Preserve `_atproto.mdt.sh`; it establishes the project's Bluesky handle. The tracker custom domain and its verification TXT record are separate from the apex.

| Host | Destination | Purpose |
| --- | --- | --- |
| `mdt.sh` | GitHub Pages, `crs48.github.io` | Landing, format guide, downloads |
| `tracker.mdt.sh` | Railway, `5xjk3k34.up.railway.app` | Discovery API and public post viewer |
| `mdtweet.com` | Existing Railway service | Existing tracker/viewer alias |

The old Railway apex binding remains available for rollback. Its previous DNS ALIAS was `lqubd02c.up.railway.app`. Restore that apex record if necessary; do not remove the new tracker host or Bluesky TXT record. Existing clients migrate the former default to `tracker.mdt.sh` while preserving settings. Older binaries need a tracker-origin update. The Pages 404 document redirects only legacy `/p/<64 lowercase hex characters>` browser links to the tracker; it does not proxy old API routes.

## Validation

The initial page was checked with Astro's type checker and a production build, then exercised in Chromium at desktop and mobile sizes: post selection, keyboard tabs, complete-file copying, and downloadable files. Each demo file is verified with the MDT CLI. The Mac preview was launched against a disposable profile and answered local status calls using the new tracker origin. The release is ad-hoc signed and **not Apple notarized**.
