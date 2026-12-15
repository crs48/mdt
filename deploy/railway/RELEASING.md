# Updating the community template

Production at `tracker.mdt.sh` runs the repository Dockerfile with `official.toml`.
It stays pinned to a reviewed commit. The separate Railway template boots a
versioned Linux package from the same repository. Template users supply only
`MDT_COMMUNITY`. They keep their own data and signing key.

```mermaid
flowchart LR
  S[Release commit] --> C[Container tests]
  C --> A[Linux package and SHA-256]
  A --> R[Versioned GitHub release]
  R --> V[Check pinned digest]
  D[(Private volume)] -->|Cached package| V
  V -->|Verified| U[Community tracker running as UID 10001]
  U -->|Log, key and archive| D
```

1. Review the source commit, the pinned Debian image in `community-image.txt`
   and the GitHub Actions results. On pushes to `release/mdt-tracker` the
   Hosting workflow runs `pack.sh` on its tested image. Download the
   `mdt-community-linux-amd64` artifact from that exact run. Check the SHA-256
   and inspect the tar listing. Only the tracker executable, built web viewer
   and fresh-community TOML belong there.
2. Create a separate, non-latest GitHub prerelease tagged `community-<short-sha>`
   at the build commit. Attach both files. Verify the public download against
   the reviewed digest. Use a new tag for every release. Never replace a
   published package in place.
3. From this directory, run `python3 test-launch.py` with Docker available.
   Then run `python3 render-start.py "$TAG" "$SHA256"` to print the start
   command. Review the entire result. The embedded digest is the trust anchor
   for the download. The command checks the cached copy on every boot,
   extracts a verified package and drops privileges before accepting traffic.
4. In a separate Railway test project select the image from
   `community-image.txt`, set the printed start command and provide a test
   slug. Attach one 2,000 MB volume at `/data`, keep a single replica,
   assign a public domain to port 8080 and set the health check to `/ready`.
   Leave Railway's automatic port assignment enabled. Verify the public
   directory and at least one signed receipt across a restart.
5. Generate a template from that project. Inspect the generated source digest,
   start command, port, volume and health check. The only required prompt is
   `MDT_COMMUNITY`. Do not include the test slug, key, volume contents or
   any credentials. Verify a new deployment has its own key and an empty feed
   before publishing or linking the template.

## Check the shared template

Set the template volume size to 2,000 MB explicitly. A generated template
may otherwise inherit the operator's plan default. Inspect the publicly
readable template using the Railway CLI. The verifier rejects an unexpected
source, checksum, prompt, route, health check or mount.

```sh
cd deploy/railway
railway api 'query {template(code:"9O4A66"){code serializedConfig}}' |
  python3 verify-template.py community-c3a5ef3 988aca3fd3a062a996dfbfc3bb7f9e38435085fbaa5e3d697cd20ebdb56818a0
```

## Recovery

Always back up the volume before changing versions. Compare the restored log
with the latest published checkpoint before returning to service. See
[the witness recovery rules](../../docs/WITNESSES.md#cost-and-backups).
A cached installer can be downloaded again. The observation history and
signing key cannot be reconstructed from it.

For the official service, keep its existing SQLite projection and classic
archive together on the same volume. Run `scripts/check-tracker-smoke.py --live`
with a freshly built CLI after promotion. Verify a known archived link and its
attachment against their pre-deploy copies. Snapshot the whole volume after
the new key is created.
