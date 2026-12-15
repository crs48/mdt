// Exercise the browser verifier against the actual Rust CLI's signed documents.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtempSync, rmSync, readFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createHash } from "node:crypto";
import { parse } from "smol-toml";
import { verify, fileBytes } from "../apps/web/src/signature.ts";

const hash = (file) => createHash("sha256").update(file).digest("hex");
const documentId = ({ header, body }) => hash(`+++\n${header}+++\n${body}`);
async function checkFixture(path, count) {
  const sealed = readFileSync(path, "utf8");
  const boundary = sealed.indexOf("\n+++\n", 4);
  const { signature, metadata } = parse(sealed.slice(4, boundary));
  metadata.reply_to ??= null;
  metadata.source ??= null;
  const fixture = {
    signature,
    metadata,
    header: sealed.slice(sealed.indexOf("\n", 4) + 1, boundary + 1),
    body: sealed.slice(boundary + 5),
  };
  fixture.id = documentId(fixture);
  await verify(fixture);
  assert.equal(fileBytes(fixture), sealed);
  await assert.rejects(verify({ ...fixture, id: hash(sealed) }));
  await assert.rejects(verify({ ...fixture, signature: signature + "=" }));
  await assert.rejects(verify({ ...fixture, signature: "00".repeat(64) }));

  const keys = 32 + 1312;
  const header = keys + 69;
  const mask = header + 64 + 2420;
  const proof = Buffer.from(signature, "base64url");
  assert.equal(proof[keys + 36], count);
  const reject = (bytes) =>
    assert.rejects(
      verify({ ...fixture, signature: bytes.toString("base64url") }),
    );
  // Keys, suite, author, leaf count, root, Ed25519, ML-DSA, mask, and siblings.
  for (const i of [
    0,
    32,
    keys,
    keys + 4,
    keys + 36,
    keys + 37,
    header,
    header + 64,
    mask,
    mask + 15,
    proof.length - 1,
  ]) {
    const bad = Buffer.from(proof);
    bad[i] ^= 1;
    await reject(bad);
  }
  await reject(proof.subarray(0, -32));
  await reject(Buffer.concat([proof, Buffer.alloc(32)]));
  // Recomputing the ID cannot authenticate edits to either header or body.
  for (const modified of [
    { ...fixture, header: fixture.header + "# appended after signing\n" },
    { ...fixture, body: fixture.body + "changed" },
  ]) {
    await assert.rejects(verify({ ...modified, id: documentId(modified) }));
  }
  await assert.rejects(
    verify({ ...fixture, metadata: { ...metadata, name: "Impostor" } }),
  );
  await assert.rejects(
    verify({ ...fixture, metadata: { ...metadata, format: "mdt.post.v99" } }),
  );
  return fixture;
}
const example = await checkFixture("examples/portable-post/post.md", 1);
const fixture = await checkFixture(
  "crates/mdt-core/tests/fixtures/sealed-post.mdt",
  7,
);
await assert.rejects(
  verify({ ...fixture, body: fixture.body.replace("�", "\uD800") }),
);
console.log(
  "Verified publication and archive proofs and rejected altered bytes, keys, signatures and witnesses.",
);
if (process.argv.includes("--fixtures-only")) process.exit(0);

const profile = mkdtempSync(join(tmpdir(), "mdt-web-signatures-"));
function cli(args, input) {
  const result = JSON.parse(
    execFileSync(
      process.env.MDT_BIN || "target/debug/mdt",
      ["--profile", profile, ...args],
      { input, encoding: "utf8" },
    ),
  );
  assert.equal(result.ok, true);
  return result.data;
}
try {
  assert.equal(
    cli(["verify", "examples/portable-post.mdt.zip"]).id,
    example.id,
  );
  assert.equal(
    cli(["verify", "crates/mdt-core/tests/fixtures/sealed-post.mdt"]).id,
    fixture.id,
  );
  const post = cli(
    ["post", "--stdin", "--literal"],
    "# Hello 🌎\n\nUnicode: café / 你好 / 𝄞\n\n```mermaid\ngraph LR\n A-->B\n```\n",
  ).post;
  assert.equal(post.metadata.format, "mdt.post.v4");
  await verify(post);
  const article = cli(
    ["post", "--stdin", "--literal"],
    "# Long article\n\n" + "Paragraph with **formatting**.\n\n".repeat(2000),
  ).post;
  assert.ok(article.body.length > 16384);
  await verify(article);
  const revision = cli(
    ["revise", post.id, "-", "--idempotency-key", "web-revision"],
    "A new signed version 🌎",
  ).post;
  await verify(revision);
  await assert.rejects(
    verify({
      ...revision,
      metadata: {
        ...revision.metadata,
        revision: { ...revision.metadata.revision, root: "f".repeat(64) },
      },
    }),
  );
  assert.equal(cli(["library", "compact"]).compacted, 3);
  assert.equal(cli(["library", "compact"]).compacted, 0);
  for (const original of [post, article, revision]) {
    const archived = cli(["read", original.id]);
    assert.notEqual(archived.signature, original.signature);
    assert.deepEqual(archived, { ...original, signature: archived.signature });
    await verify(archived);
  }
  const withdrawal = cli([
    "withdraw",
    post.id,
    "--reason",
    "Withdrawn 🌎",
  ]).withdrawal;
  await verify(withdrawal);
  assert.equal(withdrawal.metadata.format, "mdt.withdrawal.v3");
  await assert.rejects(
    verify({
      ...withdrawal,
      metadata: {
        ...withdrawal.metadata,
        withdrawal: { ...withdrawal.metadata.withdrawal, root: "f".repeat(64) },
      },
    }),
  );
  assert.equal(documentId(post), post.id);
  await assert.rejects(verify({ ...post, body: post.body + " changed" }));
  console.log(
    "Verified Rust → browser hybrid signatures for Unicode, long articles, revisions, proof compaction and withdrawals.",
  );
} finally {
  rmSync(profile, { recursive: true, force: true });
}
