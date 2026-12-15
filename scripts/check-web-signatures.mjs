// Exercise the browser verifier against the actual Rust CLI's signed documents.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtempSync, rmSync, readFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import { createHash } from "node:crypto";
import { verify, fileBytes } from "../apps/web/src/signature.ts";
const profile = mkdtempSync(join(tmpdir(), "mdt-web-signatures-"));
const hash = (file) => createHash("sha256").update(file).digest("hex");
function cli(args, input) {
  return JSON.parse(
    execFileSync("target/debug/mdt", ["--profile", profile, ...args], {
      input,
      env: { ...process.env, MDT_EPHEMERAL_PROFILE: profile },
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
async function checkFixture(name) {
  const path = join("crates/mdt-core/tests/fixtures", name);
  const { post } = cli(["ingest", path]);
  await checkStored(post);
  assert.deepEqual(Buffer.from(fileBytes(post)), readFileSync(path));
  return post;
}
try {
  const publish = (input) => cli(["post", "--stdin", "--literal"], input).post;
  const post = publish(
    "# Hello 🌎\n\nUnicode: café / 你好 / 𝄞\n\n```mermaid\ngraph LR\n A-->B\n```\n",
  );
  assert.equal(post.metadata.format, "mdt.post.v3");
  await checkStored(post);
  // Reading a signed public post works offline. Creating a circle needs a verified account.
  const assisted = await checkFixture("sealed-ai-circle.mdt");
  assert.equal(assisted.metadata.ai[0].model, "demo");
  assert.equal(assisted.metadata.feedback.stack_trace, "example");
  await assert.rejects(
    verify({ ...assisted, metadata: { ...assisted.metadata, ai: [] } }),
    /differs/,
  );
  const addressed = await checkFixture("sealed-circle-post.mdt");
  const circleId = "K3yq7mV2_nP8sW4x";
  assert.equal(addressed.metadata.format, post.metadata.format);
  assert.ok(
    addressed.body.startsWith(`<!-- mdt.audience {"id":"${circleId}"} -->`),
  );
  const retargeted = {
    ...addressed,
    body: addressed.body.replace(circleId, "another-group-id"),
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
  const fixture = await checkFixture("sealed-post.mdt");
  const { metadata } = fixture;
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
