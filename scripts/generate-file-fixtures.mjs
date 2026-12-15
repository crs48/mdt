// Disposable fixture identities only. Sign deterministic test vectors with
// Node Ed25519 and Noble ML-DSA-44 for verification in Rust and the browser.
import { ml_dsa44 } from "@noble/post-quantum/ml-dsa.js";
import {
  createPrivateKey,
  createPublicKey,
  sign,
  createHash,
} from "node:crypto";
import { readFileSync, writeFileSync, unlinkSync } from "node:fs";
import { stringify } from "smol-toml";
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";
const root = new URL("../", import.meta.url);
const filePath = (name) => new URL(name, root);
const hash = (...parts) =>
  parts.reduce((h, b) => h.update(b), createHash("sha256")).digest();
const suite = Buffer.from("MDP1");

// Generate the whole tree independently of the browser's single-leaf verifier.
function tree(ids, index, witness) {
  if (index !== null && (index < 0 || index >= ids.length)) {
    const sibling = tree(ids, null, []);
    witness.push(sibling);
    return sibling;
  }
  if (ids.length === 1) return hash(Buffer.of(0), ids[0]);
  const k = 2 ** Math.floor(Math.log2(ids.length - 1));
  return hash(
    Buffer.of(1),
    tree(ids.slice(0, k), index, witness),
    tree(ids.slice(k), index === null ? null : index - k, witness),
  );
}

export function sealFixture({
  seed,
  name,
  body,
  reply_to = null,
  attachments = [],
  nonce = "11".repeat(16),
  count = 1,
  index = 0,
  fields = {},
  transformHeader = (value) => value,
}) {
  const privateKey = createPrivateKey({
    key: Buffer.concat([
      Buffer.from("302e020100300506032b657004220420", "hex"),
      Buffer.alloc(32, seed),
    ]),
    format: "der",
    type: "pkcs8",
  });
  const ed = createPublicKey(privateKey)
    .export({ format: "der", type: "spki" })
    .subarray(-32);
  const pq = ml_dsa44.keygen(Buffer.alloc(32, seed + 64));
  const author = hash("MDT author v1\0", suite, ed, hash(pq.publicKey));
  const metadata = {
    format: "mdt.post.v5",
    author: author.toString("hex"),
    name,
    created_at: 1795900000,
    nonce,
    reply_to,
    source: null,
    attachments,
    ...fields,
  };
  const header = transformHeader(
    "# This comment is signed and must remain byte-for-byte intact.\n" +
      stringify({ metadata }),
  );
  const bodyBytes = `+++\n${header}+++\n${body}`;
  const ids = Array.from({ length: count }, (_, i) =>
    hash(i === index ? bodyBytes : bodyBytes + `Sibling ${i}\n`),
  );
  const witness = [];
  const cert = Buffer.concat([
    suite,
    author,
    Buffer.of(count),
    tree(ids, index, witness),
  ]);
  const message = Buffer.concat([Buffer.from("MDT document batch v1\0"), cert]);
  const mask = Buffer.from(
    (1n << BigInt(index)).toString(16).padStart(32, "0"),
    "hex",
  );
  const signature = Buffer.concat([
    ed,
    pq.publicKey,
    cert,
    sign(null, message, privateKey),
    ml_dsa44.sign(message, pq.secretKey, { extraEntropy: false }),
    mask,
    ...witness,
  ]).toString("base64url");
  const raw = `+++\nsignature = "${signature}"\n${header}+++\n${body}`;
  return {
    metadata,
    body,
    signature,
    header,
    id: ids[index].toString("hex"),
    raw,
  };
}
if (import.meta.main ?? process.argv[1] === fileURLToPath(import.meta.url)) {
  const mediaHash =
    "eaa4a94ea300e0d2c775968cbe42f0b5b51ceafdeb73d64e9efddf6d4e880865";
  const media = readFileSync(
    filePath(`examples/portable-post/media/${mediaHash}`),
  );
  if (hash(media).toString("hex") !== mediaHash)
    throw new Error("Example media changed");
  const body = `# A post you can keep\n\nThis post keeps its ID when the author replaces its publication proof with an archive proof. The signing keys are disposable and make no real-world identity claim.\n\n![pixel.png](media/${mediaHash})\n`;
  const example = sealFixture({
    seed: 7,
    name: "MDT format example",
    body,
    attachments: [
      {
        hash: mediaHash,
        name: "pixel.png",
        mime: "image/png",
        size: media.length,
      },
    ],
  });
  writeFileSync(filePath("examples/portable-post/post.md"), example.raw);
  const golden = sealFixture({
    seed: 8,
    name: "Unicode 世界 café",
    body: "Exact body bytes: e\u0301 / é / 𝄞 / �\r\n+++\n",
    count: 7,
    index: 2,
  });
  writeFileSync(
    filePath("crates/mdt-core/tests/fixtures/sealed-post.mdt"),
    golden.raw,
  );
  const circlePost = sealFixture({
    seed: 11,
    name: "MDT circle example",
    body: '<!-- mdt.audience {"id":"K3yq7mV2_nP8sW4x"} -->\n\nWalk?',
  });
  writeFileSync(
    filePath("crates/mdt-core/tests/fixtures/sealed-circle-post.mdt"),
    circlePost.raw,
  );
  const assisted = sealFixture({
    seed: 12,
    name: "Anonymous",
    body: '<!-- mdt.audience {"id":"iay9gu7VsTS8B5ud"} -->\n\nWalk?',
    fields: {
      ai: [
        {
          provider: "codex",
          model: "demo",
          reported: true,
          chat_history: "Help draft a walk invitation.",
        },
      ],
      feedback: { version: "demo", area: "Desktop", stack_trace: "example" },
    },
  });
  writeFileSync(
    filePath("crates/mdt-core/tests/fixtures/sealed-ai-circle.mdt"),
    assisted.raw,
  );
  const landing = process.argv.includes("--landing");
  if (landing) {
    const old = JSON.parse(
      readFileSync(filePath("apps/landing/src/data/thread.json"), "utf8"),
    );
    let parent = null;
    const thread = old.map((entry, i) => {
      const post = sealFixture({
        seed: i % 2 ? 10 : 9,
        name: entry.name,
        body: entry.body,
        reply_to: parent,
        nonce: (i + 1).toString(16).padStart(2, "0").repeat(16),
      });
      parent = post.id;
      return {
        ...entry,
        id: post.id,
        author: post.metadata.author,
        replyTo: post.metadata.reply_to,
        raw: post.raw,
        filename: `${post.id}.mdt`,
      };
    });
    for (const entry of old) {
      try {
        unlinkSync(
          filePath(`apps/landing/public/examples/thread/${entry.filename}`),
        );
      } catch (error) {
        if (error.code !== "ENOENT") throw error;
      }
    }
    for (const entry of thread)
      writeFileSync(
        filePath(`apps/landing/public/examples/thread/${entry.filename}`),
        entry.raw,
      );
    writeFileSync(
      filePath("apps/landing/src/data/thread.json"),
      JSON.stringify(thread, null, 2) + "\n",
    );
  }
  // Fixed ZIP metadata keeps downloadable fixtures reproducible too.
  execFileSync("python3", [
    "-c",
    `from pathlib import Path
from zipfile import ZipFile, ZipInfo, ZIP_DEFLATED
import sys
root=Path(sys.argv[1])
def add(z, path, name):
    info=ZipInfo(name, date_time=(2026, 1, 1, 0, 0, 0))
    info.compress_type=ZIP_DEFLATED
    info.external_attr=0o100644 << 16
    z.writestr(info, path.read_bytes())
with ZipFile(root/'examples/portable-post.mdt.zip','w',ZIP_DEFLATED) as z:
    add(z, root/'examples/portable-post/post.md','post.md')
    for p in sorted((root/'examples/portable-post/media').iterdir()): add(z,p,'media/'+p.name)
if sys.argv[2] == "landing":
    with ZipFile(root/'apps/landing/public/examples/mdt-example-thread.zip','w',ZIP_DEFLATED) as z:
        for p in sorted((root/'apps/landing/public/examples/thread').glob('*.mdt')): add(z,p,p.name)
`,
    fileURLToPath(root),
    landing ? "landing" : "core",
  ]);
  console.log("Regenerated hybrid signature fixtures and examples.");
}
