# Signed portable example

`post.md` is a genuine `mdt.post.v1` document with TOML front matter and its referenced image in `media/`. The key was generated only for this fixture and its private part discarded. It does not claim a real person's identity. Header formatting/comments may change, but changing metadata values or exact Markdown body bytes invalidates the signature.

This example was converted from JSON to TOML without the private key. Its original ID and signature remain unchanged. The original JSON file is retained as a [compatibility fixture](../../crates/mdt-core/tests/fixtures/legacy-post.md).

```sh
mdt verify examples/portable-post/post.md
mdt verify examples/portable-post.mdt.zip
mdt ingest examples/portable-post.mdt.zip
```

Ingestion verifies and retains the example locally. It does not publish or crosspost it. `README.md` is explanatory material outside the ZIP bundle; the bundle contains only `post.md` and signed media.
