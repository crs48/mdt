#!/bin/sh
set -eu
# Railway mounts an initially root-owned persistent volume.
install -d -m 700 -o 10001 -g 10001 "$MDT_TRACKER_DATA"
exec gosu 10001:10001 mdt-tracker
