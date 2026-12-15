// Exercise the browser verifier against the actual Rust CLI's signed documents.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtempSync, rmSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import { createHash } from "node:crypto";
import { parse } from "smol-toml";
import {
  stripChoiceList,
  stripPromptHeading,
} from "../apps/desktop/src/questionMarker.ts";
import {
  verify,
  fileBytes,
  verifyPostBytes,
  maxFile,
} from "../apps/web/src/signature.ts";
import { boundedBody } from "../apps/web/src/verified-media.ts";
import { sealFixture } from "./generate-file-fixtures.mjs";

const hash = (file) => createHash("sha256").update(file).digest("hex");
const canonicalFile = ({ header, body }) => `+++\n${header}+++\n${body}`;
const documentId = (post) => hash(canonicalFile(post));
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
  assert.equal(await verify(fixture), "Ed25519 + ML-DSA-44");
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
// Keep the public demo, its signed files and its reply chain in sync.
let parent = null;
for (const entry of JSON.parse(
  readFileSync("apps/landing/src/data/thread.json", "utf8"),
)) {
  assert.equal(entry.filename, entry.id + ".mdt");
  const post = await checkFixture(
    "apps/landing/public/examples/thread/" + entry.filename,
    1,
  );
  assert.equal(post.id, entry.id);
  assert.equal(post.metadata.format, "mdt.post.v5");
  assert.equal(post.metadata.author, entry.author);
  assert.equal(post.metadata.name, entry.name);
  assert.equal(post.body, entry.body);
  assert.equal(entry.replyTo, parent);
  assert.equal(post.metadata.reply_to, parent);
  assert.equal(fileBytes(post), entry.raw);
  parent = post.id;
}
for (const name of [
  "post",
  "question",
  "answer",
  "other",
  "report",
  "reuse",
  "independent",
  "shared-report",
])
  await checkFixture(`docs/examples/questions/${name}.mdt`, 1);
await assert.rejects(
  verify({ ...fixture, body: fixture.body.replace("�", "\uD800") }),
);
console.log(
  "Verified publication and archive proofs and rejected altered bytes, keys, signatures and witnesses.",
);

// Sign the malformed cases too, so rejection cannot be caused by stale proofs.
function signed(fields = {}, options = {}) {
  const { raw, ...post } = sealFixture({
    seed: 12,
    name: "Mira",
    body: "A day outside",
    fields,
    ...options,
  });
  assert.equal(fileBytes(post), raw);
  return post;
}
const options = [
  { id: "walk", label: "A long walk" },
  { id: "ride", label: "A bike ride" },
];
const question = {
  kind: "question",
  v: 1,
  prompt: "Where?",
  scope: "shared",
  mode: "multiple",
  options,
};
for (const nl of ["\n", "\r\n"]) {
  const intro = "# Where?" + nl + nl;
  assert.equal(
    stripPromptHeading(intro + "An invitation", question.prompt),
    "An invitation",
  );
  assert.equal(stripPromptHeading("Where?" + nl, question.prompt), "");
  assert.equal(
    stripPromptHeading("# Where else?", question.prompt),
    "# Where else?",
  );
  const list = options.map(({ label }) => "- " + label).join(nl);
  assert.equal(stripChoiceList(intro + list, options), "# Where?");
  assert.equal(stripChoiceList(intro + list + nl, options), "# Where?");
  const other = intro + list + nl + "- A swim" + nl;
  assert.equal(stripChoiceList(other, options), other);
}
assert.equal(stripChoiceList("Where?", options), "Where?");
const poll = signed({ interaction: question });
const reply_to = poll.id;
const answer = { kind: "answer", v: 1, profile: false, choice_ids: ["walk"] };
const report = {
  kind: "poll_report",
  v: 1,
  scope: "public_local",
  question_ids: [reply_to],
  respondents: 1,
  counts: { walk: 1, ride: 1 },
  unresolved: 0,
};
const pad = (length) => (header) =>
  header + "#" + "x".repeat(length - Buffer.byteLength(header) - 2) + "\n";
const maxHeader = 64 * 1024;
const maxBody = 256 * 1024;
const padded = signed(
  { interaction: question },
  { transformHeader: pad(maxHeader) },
);
const large = signed(
  { interaction: question },
  {
    body: "🌎".repeat(maxBody / 4),
    transformHeader: pad(maxHeader),
  },
);
const reused = signed(
  { interaction: { ...question, reuse_of: poll.id } },
  { body: "Who else is in?" },
);
const covered = [poll.id, reused.id].sort();
const maxCoverage = [
  poll.id,
  ...Array.from({ length: 127 }, (_, i) => i.toString(16).padStart(64, "0")),
].sort();
const accepted = [
  reused,
  signed({ interaction: { ...question, scope: "independent" } }),
  signed({ interaction: { ...question, prompt: "🌎".repeat(300) } }),
  signed({ interaction: { ...report, question_ids: covered }, reply_to }),
  signed({ interaction: { ...report, question_ids: maxCoverage }, reply_to }),
  poll,
  padded,
  large,
  signed({ interaction: answer, reply_to }),
  signed({ interaction: report, reply_to }),
  signed({ interaction: { kind: "answer", v: 1, profile: true }, reply_to }),
  signed({
    interaction: { ...question, mode: "text", options: [] },
  }),
];
for (const post of accepted) await verify(post);
for (const key of Object.keys(poll)) {
  const incomplete = { ...poll };
  delete incomplete[key];
  await assert.rejects(verify(incomplete), /Invalid MDT document fields/);
}
await assert.rejects(
  verify({ ...poll, extra: true }),
  /Invalid MDT document fields/,
);
const { interaction: omitted, ...missing } = poll.metadata;
for (const metadata of [missing, { ...poll.metadata, extra: true }])
  await assert.rejects(
    verify({ ...poll, metadata }),
    /differs from the signed header/,
  );

// Bound streamed responses before JSON decoding and reject mismatched routes.
async function readVerifiedPost(response, id) {
  return (await verifyPostBytes(await boundedBody(response, maxFile), id)).post;
}
await assert.rejects(
  readVerifiedPost(Response.json(poll), large.id),
  /different post/,
);
const bytes = Buffer.from(JSON.stringify(large));
const split = bytes.indexOf("🌎") + 1;
const chunks = new ReadableStream({
  start(controller) {
    controller.enqueue(bytes.subarray(0, split));
    controller.enqueue(bytes.subarray(split));
    controller.close();
  },
});
assert.deepEqual(await readVerifiedPost(new Response(chunks), large.id), large);
let cancelled = false;
const oversized = new ReadableStream({
  start(controller) {
    controller.enqueue(new Uint8Array(512 * 1024));
    controller.enqueue(new Uint8Array(1));
  },
  cancel() {
    cancelled = true;
  },
});
await assert.rejects(
  readVerifiedPost(new Response(oversized), large.id),
  /exceeds limit/,
);
assert.ok(cancelled);
assert.equal(Buffer.byteLength(large.header), maxHeader);
assert.equal(Buffer.byteLength(large.body), maxBody);
await assert.rejects(
  verify({
    ...poll,
    metadata: {
      ...poll.metadata,
      interaction: { ...question, mode: "single" },
    },
  }),
  /differs from the signed header/,
);
const { prompt: removedPrompt, ...noPrompt } = question;
const { scope: removedScope, ...noScope } = question;
const { question_ids: removedIds, ...noCoverage } = report;
const rejected = [
  signed({ interaction: noPrompt }),
  signed({ interaction: noScope }),
  signed({ interaction: { ...question, scope: "everyone" } }),
  signed({ interaction: { ...question, reuse_of: "abc" } }),
  signed({
    interaction: { ...question, scope: "independent", reuse_of: poll.id },
  }),
  ...[
    "",
    " ",
    " Where?",
    "Where?\u00a0",
    "Where\nnow?",
    "A\tB",
    "A\u2028B",
    "A\u2029B",
    "🌎".repeat(301),
  ].map((prompt) => signed({ interaction: { ...question, prompt } })),
  signed({ interaction: noCoverage, reply_to }),
  ...[
    [],
    ["invalid"],
    [reused.id],
    [reply_to, reply_to],
    covered.toReversed(),
    [...maxCoverage, "f".repeat(64)],
  ].map((question_ids) =>
    signed({ interaction: { ...report, question_ids }, reply_to }),
  ),
  // Nonfinite TOML numbers must not turn into an absent optional field.
  signed({}, { transformHeader: (header) => header + "reply_to = nan\n" }),
  signed({
    interaction: {
      ...question,
      options: options.map(({ id, label }) => [id, label]),
    },
  }),
  signed({ interaction: { ...question, extra: true } }),
  signed({ interaction: { ...question, v: 2 } }),
  signed({ interaction: { ...question, options: [options[0], options[0]] } }),
  signed({
    interaction: {
      ...question,
      options: [options[0], { id: "ride", label: "🌎".repeat(31) }],
    },
  }),
  signed({ interaction: { ...question, mode: "text" } }),
  signed({ interaction: answer }),
  signed({ interaction: { ...answer, choice_ids: ["constructor"] }, reply_to }),
  signed({
    interaction: { ...answer, choice_ids: ["walk", "walk"] },
    reply_to,
  }),
  signed({ interaction: { ...report, respondents: 0 }, reply_to }),
  signed({
    interaction: report,
    reply_to,
    revision: { root: reply_to, parents: [reply_to] },
  }),
  signed({
    interaction: question,
    source: {
      platform: "x",
      account: "A",
      post_id: "id",
      url: "https://example.org",
      created_at: "",
    },
  }),
  signed({}, { transformHeader: pad(maxHeader + 1) }),
  signed({}, { body: "x".repeat(maxBody + 1) }),
  // Escaping keeps this body inside its own byte limit but overflows the wire budget.
  signed({}, { body: '"'.repeat(maxBody) }),
];
for (const post of rejected) await assert.rejects(verify(post));
// The public reader preserves archived links. The v5 CLI only ingests current files.
const archivedV4 = signed({ format: "mdt.post.v4" });
assert.equal(await verify(archivedV4), "Ed25519 + ML-DSA-44");
rejected.push(archivedV4);
for (const format of ["mdt.post.v3", "mdt.post.v4"]) {
  await assert.rejects(
    verify(signed({ format, interaction: question })),
    /interaction/,
  );
}
await assert.rejects(
  verify(
    signed({ format: "mdt.post.v4" }, { transformHeader: pad(16 * 1024 + 1) }),
  ),
  /Archived header/,
);

// Exercise the parser budget independently of the closed-world metadata schema.
const keys = (n) =>
  Array.from({ length: n }, (_, i) => "k" + i + "=1").join("\n");
for (const [prefix, error] of [
  ["a.b.c.d.e.f.g.h.i=1", /nesting/],
  ["a=[" + "0,".repeat(257) + "]", /collection entries/],
  [keys(257), /collection entries/],
  [
    Array.from(
      { length: 4 },
      (_, i) => "[section" + i + "]\n" + keys(256),
    ).join("\n"),
    /header fields/,
  ],
]) {
  const post = signed(
    {},
    { transformHeader: (header) => prefix + "\n" + header },
  );
  await assert.rejects(verify(post), error);
  rejected.push(post);
}
console.log(
  "Verified signed v5 interactions, header structure limits and UTF-8 byte budgets.",
);
if (process.argv.includes("--benchmark")) {
  for (const post of [poll, padded, large]) {
    const samples = [];
    for (let i = 0; i < 110; i++) {
      const start = performance.now();
      await verify(post);
      if (i >= 10) samples.push(performance.now() - start);
    }
    samples.sort((a, b) => a - b);
    console.log({
      headerBytes: Buffer.byteLength(post.header),
      bodyBytes: Buffer.byteLength(post.body),
      medianMs: samples[49],
      p95Ms: samples[94],
    });
  }
}
if (process.argv.includes("--fixtures-only")) process.exit(0);

const profile = mkdtempSync(join(tmpdir(), "mdt-web-signatures-"));
function cli(args, input) {
  const result = JSON.parse(
    execFileSync(
      process.env.MDT_BIN ||
        process.env.MDT_CLI ||
        join(process.env.CARGO_TARGET_DIR || "target", "debug", "mdt"),
      ["--profile", profile, ...args],
      {
        input,
        encoding: "utf8",
        env: { ...process.env, MDT_EPHEMERAL_PROFILE: profile },
      },
    ),
  );
  assert.equal(result.ok, true);
  return result.data;
}
// The library stores canonical bytes with a detached proof. A portable
// export adds the signature line, preserving the exact header and body.
async function checkStored(post) {
  assert.equal(await verify(post), "Ed25519 + ML-DSA-44");
  const { path } = cli(["path", post.id]);
  const stored = readFileSync(path);
  assert.equal(basename(path), post.id + ".mdt");
  assert.equal(hash(stored), post.id);
  assert.deepEqual(Buffer.from(canonicalFile(post)), stored);
}

async function checkIngest(name) {
  const path = join("crates/mdt-core/tests/fixtures", name);
  const { post } = cli(["ingest", path]);
  await checkStored(post);
  assert.deepEqual(Buffer.from(fileBytes(post)), readFileSync(path));
  return post;
}

try {
  const temp = join(profile, "test.mdt");
  for (const post of accepted) {
    writeFileSync(temp, fileBytes(post));
    assert.equal(cli(["verify", temp]).id, post.id);
  }
  for (const post of rejected) {
    writeFileSync(temp, fileBytes(post));
    assert.throws(() => cli(["verify", temp]));
  }
  rmSync(temp);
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
  assert.equal(post.metadata.format, "mdt.post.v5");
  await checkStored(post);
  // A signed public circle example is readable offline. Creating a circle needs a verified account.
  const assisted = await checkIngest("sealed-ai-circle.mdt");
  assert.equal(assisted.metadata.ai[0].model, "demo");
  assert.equal(assisted.metadata.feedback.stack_trace, "example");
  await assert.rejects(
    verify({ ...assisted, metadata: { ...assisted.metadata, ai: [] } }),
    /differs/,
  );
  const addressed = await checkIngest("sealed-circle-post.mdt");
  const circleId = "K3yq7mV2_nP8sW4x";
  assert.equal(addressed.metadata.format, post.metadata.format);
  assert.ok(
    addressed.body.startsWith(`<!-- mdt.audience {"id":"${circleId}"} -->`),
  );
  const retargeted = {
    ...addressed,
    body: addressed.body.replace(circleId, "another-group-id"),
  };
  retargeted.id = documentId(retargeted);
  await assert.rejects(verify(retargeted), /signed batch/);
  const article = cli(
    ["post", "--stdin", "--literal"],
    "# Long article\n\n" + "Paragraph with **formatting**.\n\n".repeat(2000),
  ).post;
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
  assert.equal(cli(["library", "compact"]).compacted, 3);
  assert.equal(cli(["library", "compact"]).compacted, 0);
  for (const original of [post, article, revision]) {
    const archived = cli(["read", original.id]);
    assert.notEqual(archived.signature, original.signature);
    assert.deepEqual(archived, { ...original, signature: archived.signature });
    await checkStored(archived);
  }
  const withdrawal = cli([
    "withdraw",
    post.id,
    "--reason",
    "Withdrawn 🌎",
  ]).withdrawal;
  await checkStored(withdrawal);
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
  assert.equal((await checkIngest("sealed-post.mdt")).id, fixture.id);
  // Go through the actual draft parser and edit flow. Keep the prose identical
  // so that only the signed selection tells these two ballots apart.
  function publishDraft(fields, body) {
    const { path } = cli(["draft", "new"]);
    const header = readFileSync(path, "utf8").split("\n+++\n")[0];
    writeFileSync(path, [header, fields, "+++", body].join("\n"));
    return cli(["publish", path, "--literal"]).post;
  }
  const prompt = publishDraft(
    `[interaction]
kind = "question"
v = 1
prompt = "Where?"
scope = "shared"
mode = "multiple"
options = [{id="walk",label="A long walk"},{id="ride",label="A bike ride"}]`,
    "Where?",
  );
  await verify(prompt);
  assert.deepEqual(prompt.metadata.interaction, question);
  const ballot = publishDraft(
    `reply_to = "${prompt.id}"
[interaction]
kind = "answer"
v = 1
profile = false
choice_ids = ["walk"]`,
    "My pick.",
  );
  await verify(ballot);
  assert.deepEqual(ballot.metadata.interaction, answer);
  const { path } = cli(["draft", "edit", ballot.id]);
  writeFileSync(path, readFileSync(path, "utf8").replace('"walk"', '"ride"'));
  const edited = cli(["publish", path, "--literal"]).post;
  await verify(edited);
  assert.equal(edited.body, ballot.body);
  assert.equal(edited.metadata.reply_to, prompt.id);
  assert.equal(edited.metadata.revision.root, ballot.id);
  assert.deepEqual(edited.metadata.interaction.choice_ids, ["ride"]);
  console.log("Verified typed poll drafts, ballots and metadata-only edits.");
  assert.equal(documentId(post), post.id);
  await assert.rejects(verify({ ...post, body: post.body + " changed" }));
  const alteredSignature =
    (post.signature.startsWith("A") ? "B" : "A") + post.signature.slice(1);
  await assert.rejects(verify({ ...post, signature: alteredSignature }));
  console.log(
    "Verified Rust and browser signatures against stored files for circles, AI credits, Unicode, long articles, revisions, proof compaction and withdrawals.",
  );
} finally {
  rmSync(profile, { recursive: true, force: true });
}
