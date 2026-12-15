#!/bin/sh
# Embedded in the template. The release tag and SHA-256 are fixed at publication.
set -eu
test -n "$MDT_COMMUNITY"
test -d /data
umask 077
file=/data/$digest.tar.gz
verify() { echo "$digest  $1" | sha256sum -c --status -; }
if ! verify "$file" 2>/dev/null; then
  curl -fsSL --proto =https --proto-redir =https --retry 2 --max-time 35 "https://github.com/crs48/mdt/releases/download/$tag/mdt-community-linux-amd64.tar.gz" -o "$file.tmp"
  verify "$file.tmp"
  mv "$file.tmp" "$file"
fi
install -d -m 700 -o 10001 -g 10001 /data/mdt
umask 022
tar -xzf "$file" -C / --no-same-owner -p
umask 077
export HOST=0.0.0.0 MDT_TRACKER_DATA=/data/mdt MDT_WEB_DIR=/app/web MDT_TRACKER_CONFIG=/app/config/community.toml
exec setpriv --reuid=10001 --regid=10001 --clear-groups --no-new-privs /usr/local/bin/mdt-tracker serve
