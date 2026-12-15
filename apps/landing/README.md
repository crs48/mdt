# MDT landing page

The public site at <https://mdt.sh> is an Astro static build with Tailwind CSS and a small React/shadcn tabs island. GitHub Pages publishes only `apps/landing/dist`.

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
- `src/data/thread.json` contains three signed v5 MDT files made with disposable identities.
- `public/examples/` contains the full files and a ZIP with one entry per signed post. No private keys are included.
- `src/pages/format.astro`: concise guide to the implemented format.
- `src/data/downloads.json` lists the stable GitHub release filenames used by both the website and the build scripts.

The demo abbreviates long identifiers only on screen. Clipboard and download actions contain the full verifiable file. It works without fetching data from the tracker. No analytics, cookies, external fonts, or live account data are needed.

## Publishing

The [landing page workflow](../../.github/workflows/website.yml) builds and deploys changes under `apps/landing/` and changes to the workflow itself. A push to `main` can publish the site while a desktop build is running. Before deploying, it checks the four installer names and digests against the public checksum file of the latest desktop release. If you deliberately change installer filenames, update `src/data/downloads.json` and rerun the site deployment once the new assets are available.

The [desktop workflow](../../.github/workflows/pages.yml) compares [desktop inputs](../../scripts/desktop-inputs.mjs) with the last published desktop tag. Changes to the app, shared code, embedded templates, dependency locks, packaging scripts or installer filenames can trigger a build. Copy, CSS and the landing page lockfile are independent. Keep the input list current when adding an embedded file or shared dependency.

The [version planner](../../scripts/desktop-release.mjs) uses only commits that touch those inputs, including merged branches and unshipped changes from skipped or failed runs. It picks one bump using the [commit conventions](../../CONTRIBUTING.md#desktop-versions). The version flows into each native package, the signing checks and the GitHub release tag.

Desktop runs on main are serialized so two builds cannot claim the same version. A retry keeps the original tag. A fresh manual dispatch from an already released commit takes a patch bump, which allows a new signed build of that revision. A draft from another run reserves its tag without hiding unreleased changes. The public release notes group changes and put migration warnings first.

Run `node --test scripts/desktop-release.test.mjs` and `bash scripts/check-release.sh` to check the planner and publisher offline.

| Download | Build |
| --- | --- |
| macOS | Universal ZIP for Apple silicon and Intel, ad-hoc signed in preview mode |
| Windows | x64 NSIS installer, unsigned in preview mode |
| Linux | x86_64 AppImage and amd64 Debian package |

The [builder](../../scripts/build-desktop.sh) runs once on each OS. The Mac job unpacks the ZIP into a temporary folder, checks both architectures, the signature and invitation metadata, then runs the app against a disposable profile. The website job runs the detection tests, Astro checks and a production build, and verifies the download URLs.

The [publisher](../../scripts/publish-desktop.sh) waits for all four packages, tests, native credential recovery and security checks on the same commit. [Release mode](../../docs/SECURITY_REVIEW.md#desktop-release-gates) controls platform signing. Both modes attest all four packages before publishing. It checks that the desktop inputs are still current on `main`, publishes the assets and `SHA256SUMS.txt` together, and downloads them anonymously to verify their hashes. Superseded builds cannot displace a newer release. A retry reuses published files. Only the publishing job gets repository write access.

[mdt.sh](https://mdt.sh/#download) uses GitHub's public `releases/latest/download/<filename>` links. Desktop previews are regular releases marked Latest, so reserve that slot for complete desktop releases. Publish other products as prereleases or with `--latest=false`. Pages deploys after verification and uses the custom domain configured in GitHub. No binaries are checked into Git or copied into the site. If a platform fails, the previous working release stays available.

To check recommendations locally, run `node --test apps/landing/tests/platform.test.mjs` from the repository root with Node 24. Detection runs entirely in the browser. All platforms are available even with JavaScript disabled.

## Domains and rollback

The Vercel DNS zone for `mdt.sh` belongs to `chris-smothers-projects`. Preserve `_atproto.mdt.sh`; it establishes the project's Bluesky handle. The tracker custom domain and its verification TXT record are separate from the apex.

| Host | Destination | Purpose |
| --- | --- | --- |
| `mdt.sh` | GitHub Pages, `crs48.github.io` | Landing, format guide, downloads |
| `tracker.mdt.sh` | Railway, `5xjk3k34.up.railway.app` | Discovery API and public post viewer |
| `mdtweet.com` | Existing Railway service | Existing tracker/viewer alias |

The old Railway apex binding remains available for rollback. Its previous DNS ALIAS was `lqubd02c.up.railway.app`. Restore that apex record if necessary; do not remove the new tracker host or Bluesky TXT record. Existing clients migrate the former default to `tracker.mdt.sh` while preserving settings. Older binaries need a tracker-origin update. The Pages 404 document redirects only legacy `/p/<64 lowercase hex characters>` browser links to the tracker; it does not proxy old API routes.
