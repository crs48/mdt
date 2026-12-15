// Exercise the browser verifier against the actual Rust CLI's signed documents.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtempSync, rmSync, readFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import { createHash } from "node:crypto";
import { parse } from "smol-toml";
import { verify, fileBytes } from "../apps/web/src/signature.ts";
const profile = mkdtempSync(join(tmpdir(), "mdt-web-signatures-"));
const hash = (file) => createHash("sha256").update(file).digest("hex");
function cli(args, input) {
  return JSON.parse(
    execFileSync("target/debug/mdt", ["--profile", profile, ...args], {
      input,
      encoding: "utf8",
    }),
  ).data;
}
async function checkStored(post) {
  await verify(post);
  const { path } = cli(["path", post.id]);
  const stored = readFileSync(path);
  assert.equal(basename(path), post.id + ".mdt");
  assert.equal(hash(stored), post.id);
  assert.deepEqual(Buffer.from(fileBytes(post)), stored);
}
function readFixture(filename) {
  const sealed = readFileSync(
    "crates/mdt-core/tests/fixtures/" + filename,
    "utf8",
  );
  const boundary = sealed.indexOf("\n+++\n", 4);
  const { signature, metadata } = parse(sealed.slice(4, boundary));
  metadata.reply_to ??= null;
  metadata.source ??= null;
  return {
    id: hash(sealed),
    signature,
    metadata,
    header: sealed.slice(sealed.indexOf("\n", 4) + 1, boundary + 1),
    body: sealed.slice(boundary + 5),
  };
}
try {
  const publish = (input, ...args) =>
    cli(["post", "--stdin", "--literal", ...args], input).post;
  const post = publish(
    "# Hello 🌎\n\nUnicode: café / 你好 / 𝄞\n\n```mermaid\ngraph LR\n A-->B\n```\n",
  );
  assert.equal(post.metadata.format, "mdt.post.v3");
  await checkStored(post);
  // A fresh CLI profile has no verified Bluesky account. Verify a sealed
  // Rust Store fixture without connecting a live account in CI.
  const addressed = readFixture("sealed-ai-circle.mdt");
  const circle = JSON.parse(
    addressed.body.match(/^<!-- mdt\.audience (.+) -->/)[1],
  );
  assert.equal(addressed.metadata.format, post.metadata.format);
  assert.ok(!addressed.body.includes("oakland-friends"));
  assert.equal(addressed.metadata.ai[0].model, "demo");
  assert.equal(addressed.metadata.feedback.stack_trace, "example");
  await verify(addressed);
  await assert.rejects(
    verify({ ...addressed, metadata: { ...addressed.metadata, ai: [] } }),
    /differs/,
  );
  const retargeted = {
    ...addressed,
    body: addressed.body.replace(circle.id, "another-group-id"),
  };
  retargeted.id = hash(fileBytes(retargeted));
  await assert.rejects(verify(retargeted), /author signature is invalid/);
  const article = publish(
    "# Long article\n\n" + "Paragraph with **formatting**.\n\n".repeat(2000),
  );
  assert.ok(article.body.length > 16384);
  await checkStored(article);
  const revision = cli(
    ["revise", post.id, "-", "--idempotency-key", "web-revision"],
    "A new signed version 🌎",
  ).post;
  await checkStored(revision);
  await assert.rejects(
    verify({
      ...revision,
      metadata: {
        ...revision.metadata,
        revision: { ...revision.metadata.revision, root: "f".repeat(64) },
      },
    }),
  );
  const withdrawal = cli([
    "withdraw",
    post.id,
    "--reason",
    "Withdrawn 🌎",
  ]).withdrawal;
  await checkStored(withdrawal);
  assert.equal(withdrawal.metadata.format, "mdt.withdrawal.v2");
  await assert.rejects(
    verify({
      ...withdrawal,
      metadata: {
        ...withdrawal.metadata,
        withdrawal: { ...withdrawal.metadata.withdrawal, root: "f".repeat(64) },
      },
    }),
  );
  const fixture = readFixture("sealed-post.mdt");
  const { metadata } = fixture;
  await verify(fixture);
  assert.equal(hash(fileBytes(fixture)), fixture.id);
  await assert.rejects(
    verify({ ...fixture, body: fixture.body.replace("�", "\uD800") }),
  );
  // A fresh ID cannot make edited header bytes authentic.
  const modified = {
    ...fixture,
    header: fixture.header + "# appended after signing\n",
  };
  modified.id = hash(fileBytes(modified));
  await assert.rejects(verify(modified));
  await assert.rejects(
    verify({ ...fixture, metadata: { ...metadata, name: "Impostor" } }),
  );
  await assert.rejects(
    verify({ ...fixture, metadata: { ...metadata, format: "mdt.post.v99" } }),
  );
  await assert.rejects(verify({ ...post, body: post.body + " changed" }));
  const alteredSignature =
    (post.signature.startsWith("00") ? "01" : "00") + post.signature.slice(2);
  await assert.rejects(verify({ ...post, signature: alteredSignature }));
  process.stdout.write(
    "Whole-file hashes and Rust → browser signatures verified against stored files for posts, circles, Unicode, long articles, revisions, withdrawals and an independent sealed fixture; header/body/identity tampering rejected.\n",
  );
} finally {
  rmSync(profile, { recursive: true, force: true });
}
