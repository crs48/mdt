# Signed portable example

`post.md` is a genuine `mdt.post.v3` sealed file with its referenced image in
`media/`. SHA-256 of all file bytes is its ID. Changing any header comment,
whitespace or body bytes invalidates its signature. The signing key is a public,
disposable test identity; it does not identify a real person.

Regenerate the examples using `node scripts/generate-file-fixtures.mjs`.
That script signs with Node crypto; Rust and browser tests independently verify
its output, including a Unicode fixture with signed comments and mixed body line endings.

```sh
mdt verify examples/portable-post/post.md
mdt verify examples/portable-post.mdt.zip
mdt ingest examples/portable-post.mdt.zip
shasum -a 256 examples/portable-post/post.md
```

Ingestion retains the example locally. The ZIP contains the exact same sealed
`post.md` and signed media. ZIP container metadata is outside the document ID.
