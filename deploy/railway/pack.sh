#!/bin/sh
# Build the download from exactly the same image that passed the container checks.
set -eu
image=${1:-mdt-tracker:ci}
test "$(docker image inspect --format '{{.Os}}/{{.Architecture}}' "$image")" = linux/amd64
out=mdt-community-linux-amd64.tar.gz
docker run --rm --network none --read-only --entrypoint tar "$image" \
  --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner -czf - \
  -C / usr/local/bin/mdt-tracker app/web app/config/community.toml > "$out"
sha256sum "$out" > "$out.sha256"
