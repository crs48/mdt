# Signed portable example

`post.md` is a genuine `mdt.post.v1` document, with its referenced image in `media/`. The key was generated only for this fixture and its private part discarded. It does not claim a real person's identity. Do not format or edit the signed document; edits invalidate its signature.

```sh
mdt verify examples/portable-post/post.md
mdt verify examples/portable-post.mdt.zip
mdt ingest examples/portable-post.mdt.zip
```

Ingestion verifies and retains the example locally. It does not publish or crosspost it. `README.md` is explanatory material outside the ZIP bundle; the bundle contains only `post.md` and signed media.
