// Run with node --test apps/web/verification.test.mjs, without a tracker or CLI.
import { test } from "node:test";
import assert from "node:assert/strict";
import { createHash, generateKeyPairSync, sign } from "node:crypto";
import { ml_dsa44 } from "@noble/post-quantum/ml-dsa.js";
import { stringify } from "smol-toml";
import { verify, verifyBytes, fileBytes } from "./src/signature.ts";
import { communities } from "./src/communities.ts";

const hash = (...parts) =>
  parts.reduce((h, part) => h.update(part), createHash("sha256")).digest();
const { publicKey, privateKey } = generateKeyPairSync("ed25519");
const ed = publicKey.export({ type: "spki", format: "der" }).subarray(-32);
const body = "A signed post 🌍";
// Lexical field order for canonical JSON in the old format.
const fields = (format, author) => ({
  attachments: [],
  author: author.toString("hex"),
  created_at: 1795900000,
  format,
  name: "Test author",
  nonce: "aa".repeat(16),
  reply_to: null,
  source: null,
});

for (const version of [1, 2]) {
  test(`v${version} archives require the old signature and reject sealed headers`, async () => {
    const metadata = fields(`mdt.post.v${version}`, ed);
    const message = Buffer.from(
      `MDT signed post v${version}\0` + JSON.stringify({ body, metadata }),
    );
    const signature = sign(null, message, privateKey).toString("hex");
    const post = {
      metadata,
      signature,
      body,
      id: hash(message).toString("hex"),
    };
    assert.equal(await verify(post), "Archived · Ed25519");
    await assert.rejects(verify({ ...post, header: stringify({ metadata }) }));
    await assert.rejects(verify({ ...post, body: "changed" }));
    await assert.rejects(verify({ ...post, signature: "00".repeat(64) }));
    await assert.rejects(
      verify({ ...post, metadata: { ...metadata, format: "mdt.post.v4" } }),
    );
  });
}

for (const format of ["mdt.post.v3", "mdt.withdrawal.v2"]) {
  test(`${format} archives keep their signed file ID and reject downgrade attempts`, async () => {
    const metadata = {
      ...fields(format, ed),
      ...(format === "mdt.post.v3"
        ? {
            ai: [{ provider: "local", model: "demo", reported: true }],
            feedback: { version: "1", area: "web", stack_trace: "example" },
          }
        : { withdrawal: { root: "ab".repeat(32), scope: "post" } }),
    };
    const header = "# An archived file\n" + stringify({ metadata });
    const signature = sign(
      null,
      Buffer.from(`MDT signed file v1\0+++\n${header}+++\n${body}`),
      privateKey,
    ).toString("hex");
    const sealed = `+++\nsignature = "${signature}"\n${header}+++\n${body}`;
    const post = {
      metadata,
      header,
      body,
      signature,
      id: hash(sealed).toString("hex"),
    };
    assert.equal(await verify(post), "Archived · Ed25519");
    assert.equal(fileBytes(post), sealed);
    await assert.rejects(
      verify({
        ...post,
        id: hash(`+++\n${header}+++\n${body}`).toString("hex"),
      }),
    );
    const changed = { ...post, body: "edited" };
    changed.id = hash(fileBytes(changed)).toString("hex");
    await assert.rejects(verify(changed));
    const hybrid =
      format === "mdt.post.v3" ? "mdt.post.v4" : "mdt.withdrawal.v3";
    const changedHeader = header.replace(format, hybrid);
    await assert.rejects(
      verify({
        ...post,
        metadata: { ...metadata, format: hybrid },
        header: changedHeader,
        id: hash(`+++\n${changedHeader}+++\n${body}`).toString("hex"),
      }),
    );
  });
}

test("hybrid archive proofs require both signatures and the correct sibling", async () => {
  const pq = ml_dsa44.keygen();
  const suite = Buffer.from("MDP1");
  const author = hash("MDT author v1\0", suite, ed, hash(pq.publicKey));
  const metadata = fields("mdt.post.v4", author);
  const header = "# Signed\n" + stringify({ metadata });
  const id = hash(`+++\n${header}+++\n${body}`);
  const sibling = hash(Buffer.of(0), hash("other post"));
  const root = hash(Buffer.of(1), hash(Buffer.of(0), id), sibling);
  const cert = Buffer.concat([suite, author, Buffer.of(2), root]);
  const message = Buffer.concat([Buffer.from("MDT document batch v1\0"), cert]);
  const proof = Buffer.concat([
    ed,
    pq.publicKey,
    cert,
    sign(null, message, privateKey),
    ml_dsa44.sign(message, pq.secretKey),
    Buffer.alloc(15),
    Buffer.of(1),
    sibling,
  ]);
  const signature = proof.toString("base64url");
  const post = { metadata, signature, header, body, id: id.toString("hex") };
  assert.equal(await verify(post), "Ed25519 + ML-DSA-44");
  assert.equal(
    fileBytes(post),
    `+++\nsignature = "${signature}"\n${header}+++\n${body}`,
  );
  for (const offset of [1344 + 69, 1344 + 69 + 64, proof.length - 1]) {
    const altered = Buffer.from(proof);
    altered[offset] ^= 1;
    await assert.rejects(
      verify({ ...post, signature: altered.toString("base64url") }),
    );
  }
  await assert.rejects(verify({ ...post, header: undefined }));
  await assert.rejects(verify({ ...post, signature: "00".repeat(64) }));
  await assert.rejects(verify({ ...post, body: "changed" }));
});

test("site control signatures bind both keys and cannot replace document proofs", async () => {
  const digest = hash("test ML-DSA public key");
  const author = hash("MDT author v1\0", "MDP1", ed, digest);
  const id = author.toString("hex");
  const payload = Buffer.from("MDT public site v1\0{}");
  const message = Buffer.concat([
    Buffer.from("MDT control v1\0"),
    author,
    payload,
  ]);
  const proof = Buffer.concat([ed, digest, sign(null, message, privateKey)]);
  const signature = proof.toString("base64url");
  await verifyBytes(id, signature, payload);
  for (const offset of [0, 32, 64]) {
    const changed = Buffer.from(proof);
    changed[offset] ^= 1;
    await assert.rejects(
      verifyBytes(id, changed.toString("base64url"), payload),
    );
  }
  await assert.rejects(verifyBytes(id, signature, Buffer.from("different")));
  await assert.rejects(
    verifyBytes(
      ed.toString("hex"),
      sign(null, payload, privateKey).toString("hex"),
      payload,
    ),
  );
  const metadata = fields("mdt.post.v4", author);
  const header = stringify({ metadata });
  await assert.rejects(
    verify({
      metadata,
      header,
      body,
      signature,
      id: hash(`+++\n${header}+++\n${body}`).toString("hex"),
    }),
  );
});

test("directory distinguishes origins and rejects unsafe links and commands", () => {
  const here = "https://one.example";
  const remote = "https://two.example";
  const entry = {
    community: "garden",
    key: "a".repeat(64),
    description: "Garden",
    required_tag: null,
    members_only: false,
    content: true,
  };
  assert.deepEqual(communities([], here), []);
  assert.deepEqual(
    communities([entry, { ...entry, origin: remote }], here).map(
      (e) => e.origin,
    ),
    [here, remote],
  );
  for (const bad of [
    { origin: "javascript:alert(1)" },
    { origin: "https://bad'.example" },
    { origin: "https://one.example/other" },
    { origin: "http://127.0.0.1" },
    { community: "garden;ls" },
    { key: "x" },
  ]) {
    assert.throws(() => communities([{ ...entry, ...bad }], here));
  }
});
