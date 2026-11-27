#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
# Only this Compose project's disposable containers and tmpfs data are removed.
trap 'docker compose -f tests/hosting/compose.yaml down --remove-orphans >/dev/null' EXIT
# Bootstrap the bucket before the integration test (the server may restart until ready).
docker compose -f tests/hosting/compose.yaml up -d --wait --wait-timeout 90
export MDT_TEST_DATABASE_URL='postgresql://mdt:mdt-test-only@127.0.0.1:55439/mdt_hosting_test?sslmode=disable'
export MDT_S3_ENDPOINT='http://127.0.0.1:59009'
export MDT_S3_BUCKET=mdt-test MDT_S3_REGION=us-east-1 MDT_S3_ALLOW_HTTP=true
export AWS_ACCESS_KEY_ID=mdt-test AWS_SECRET_ACCESS_KEY=mdt-test-only
cargo test -p mdt-tracker --features server --test hosting -- --ignored --nocapture
