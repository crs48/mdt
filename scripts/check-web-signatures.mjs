// Exercise the browser verifier against the actual Rust CLI's signed documents.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtempSync, rmSync, readFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createHash } from "node:crypto";
import { parse } from "smol-toml";
const hash = (file) => createHash("sha256").update(file).digest("hex");
import { verify, fileBytes } from "../apps/web/src/signature.ts";
const profile = mkdtempSync(join(tmpdir(), "mdt-web-signatures-"));
try {
  const result = JSON.parse(
    execFileSync(
      "target/debug/mdt",
      ["--profile", profile, "post", "--stdin", "--literal"],
      {
        input:
          "# Hello 🌎\n\nUnicode: café / 你好 / 𝄞\n\n```mermaid\ngraph LR\n A-->B\n```\n",
        encoding: "utf8",
      },
    ),
  );
  assert.equal(result.ok, true);
  const post = result.data.post;
  assert.equal(post.metadata.format, "mdt.post.v3");
  await verify(post);
  const circle = JSON.parse(
    execFileSync("target/debug/mdt", ["--profile", profile, "rpc", "-"], {
      input: JSON.stringify({
        method: "save_circle",
        label: "oakland-friends",
      }),
      encoding: "utf8",
    }),
  ).data;
  const addressed = JSON.parse(
    execFileSync(
      "target/debug/mdt",
      [
        "--profile",
        profile,
        "post",
        "--stdin",
        "--literal",
        "--circle",
        circle.id,
      ],
      { input: "Walk?", encoding: "utf8" },
    ),
  ).data.post;
  assert.equal(addressed.metadata.format, post.metadata.format);
  assert.ok(addressed.body.includes(circle.id));
  assert.ok(!addressed.body.includes(circle.label));
  await verify(addressed);
  await assert.rejects(
    verify({
      ...addressed,
      body: addressed.body.replace(circle.id, "another-group-id"),
    }),
  );
  const article = JSON.parse(
    execFileSync(
      "target/debug/mdt",
      ["--profile", profile, "post", "--stdin", "--literal"],
      {
        input:
          "# Long article\n\n" +
          "Paragraph with **formatting**.\n\n".repeat(2000),
        encoding: "utf8",
      },
    ),
  ).data.post;
  assert.ok(article.body.length > 16384);
  await verify(article);
  const revision = JSON.parse(
    execFileSync(
      "target/debug/mdt",
      [
        "--profile",
        profile,
        "revise",
        post.id,
        "-",
        "--idempotency-key",
        "web-revision",
      ],
      { input: "A new signed version 🌎", encoding: "utf8" },
    ),
  ).data.post;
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
  const withdrawal = JSON.parse(
    execFileSync(
      "target/debug/mdt",
      ["--profile", profile, "withdraw", post.id, "--reason", "Withdrawn 🌎"],
      { encoding: "utf8" },
    ),
  ).data.withdrawal;
  await verify(withdrawal);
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
  assert.equal(hash(fileBytes(post)), post.id);
  const sealed = readFileSync(
    "crates/mdt-core/tests/fixtures/sealed-post.mdt",
    "utf8",
  );
  const boundary = sealed.indexOf("\n+++\n", 4);
  const { signature, metadata } = parse(sealed.slice(4, boundary));
  metadata.reply_to ??= null;
  metadata.source ??= null;
  const fixture = {
    id: hash(sealed),
    signature,
    metadata,
    header: sealed.slice(sealed.indexOf("\n", 4) + 1, boundary + 1),
    body: sealed.slice(boundary + 5),
  };
  await verify(fixture);
  assert.equal(fileBytes(fixture), sealed);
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
    "Whole-file hashes and Rust → browser signatures verified for posts, Unicode, long articles, revisions, withdrawals and an independent sealed fixture; header/body/identity tampering rejected.\n",
  );
} finally {
  rmSync(profile, { recursive: true, force: true });
}
