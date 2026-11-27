#!/bin/sh
set -eu
# Root-owned volumes on small hosts; Kubernetes can start directly as uid 10001.
if [ "$(id -u)" = 0 ]; then
  install -d -m 700 -o 10001 -g 10001 "$MDT_TRACKER_DATA"
  exec gosu 10001:10001 mdt-tracker "$@"
fi
mkdir -p "$MDT_TRACKER_DATA"
exec mdt-tracker "$@"
