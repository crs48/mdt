// Disposable fixture identities only. Independently sign the published file format
// with Node's crypto implementation; Rust and browser tests verify these bytes.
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
const digest = (bytes) => createHash("sha256").update(bytes).digest("hex");
function seal(
  seed,
  name,
  body,
  reply_to = null,
  attachments = [],
  nonce = "11".repeat(16),
) {
  const privateKey = createPrivateKey({
    key: Buffer.concat([
      Buffer.from("302e020100300506032b657004220420", "hex"),
      Buffer.alloc(32, seed),
    ]),
    format: "der",
    type: "pkcs8",
  });
  const author = createPublicKey(privateKey)
    .export({ format: "der", type: "spki" })
    .subarray(-32)
    .toString("hex");
  const metadata = {
    format: "mdt.post.v3",
    author,
    name,
    created_at: 1795900000,
    nonce,
    reply_to,
    source: null,
    attachments,
  };
  const header =
    "# This comment is signed and must remain byte-for-byte intact.\n" +
    stringify({ metadata });
  const bodyBytes = `+++\n${header}+++\n${body}`;
  const signature = sign(
    null,
    Buffer.from(`MDT signed file v1\0${bodyBytes}`),
    privateKey,
  ).toString("hex");
  const raw = `+++\nsignature = "${signature}"\n${header}+++\n${body}`;
  return { metadata, body, signature, header, id: digest(raw), raw };
}
const mediaHash =
  "eaa4a94ea300e0d2c775968cbe42f0b5b51ceafdeb73d64e9efddf6d4e880865";
const media = readFileSync(
  filePath(`examples/portable-post/media/${mediaHash}`),
);
if (digest(media) !== mediaHash) throw new Error("Example media changed");
const body = `# A post you can keep\n\nEvery byte of this file contributes to its ID. The signing key is disposable and makes no real-world identity claim.\n\n![pixel.png](media/${mediaHash})\n`;
const example = seal(7, "MDT format example", body, null, [
  { hash: mediaHash, name: "pixel.png", mime: "image/png", size: media.length },
]);
writeFileSync(filePath("examples/portable-post/post.md"), example.raw);
const golden = seal(
  8,
  "Unicode 世界 café",
  "Exact body bytes: e\u0301 / é / 𝄞 / �\r\n+++\n",
);
writeFileSync(
  filePath("crates/mdt-core/tests/fixtures/sealed-post.mdt"),
  golden.raw,
);
const circlePost = seal(
  11,
  "MDT circle example",
  '<!-- mdt.audience {"id":"K3yq7mV2_nP8sW4x"} -->\n\nWalk?',
);
writeFileSync(
  filePath("crates/mdt-core/tests/fixtures/sealed-circle-post.mdt"),
  circlePost.raw,
);
const old = JSON.parse(
  readFileSync(filePath("apps/landing/src/data/thread.json"), "utf8"),
);
let parent = null;
const thread = old.map((entry, i) => {
  const post = seal(
    i % 2 ? 10 : 9,
    entry.name,
    entry.body,
    parent,
    [],
    (i + 1).toString(16).padStart(2, "0").repeat(16),
  );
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
with ZipFile(root/'apps/landing/public/examples/mdt-example-thread.zip','w',ZIP_DEFLATED) as z:
    for p in sorted((root/'apps/landing/public/examples/thread').glob('*.mdt')): add(z,p,p.name)
`,
  fileURLToPath(root),
]);
console.log("Regenerated sealed-file fixtures and downloadable examples.");
