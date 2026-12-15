# Signed portable example

`post.md` is a portable `mdt.post.v5` file with its referenced image in
`media/`. Its second line carries an Ed25519 and ML-DSA-44 proof signed by
disposable test keys. The post ID is SHA-256 of the exact file after removing
that line and its terminating LF. This lets a later archive proof replace
the original proof while preserving all references to the post. Changing any
header comment, whitespace or body byte invalidates the proof.

The browser check verifies this singleton publication and a seven-leaf
archive proof, then checks that altered signatures and content are rejected.

```sh
mdt verify examples/portable-post/post.md
mdt verify examples/portable-post.mdt.zip
mdt ingest examples/portable-post.mdt.zip
node scripts/check-web-signatures.mjs --fixtures-only
```

Ingestion retains the example locally. The ZIP contains the same sealed
`post.md` and signed media. ZIP container metadata is outside the document ID.
