import { ed25519 } from "@noble/curves/ed25519.js";
import { ml_dsa44 } from "@noble/post-quantum/ml-dsa.js";
import { parse } from "smol-toml";
import { z } from "zod";
import type { Post } from "../../desktop/src/types";

export type WebPost = Omit<Post, "header"> & { header?: string };

const encoder = new TextEncoder();
const id = z.string().regex(/^[0-9a-f]{64}$/);
const integer = z
  .bigint()
  .min(0n)
  .max(9_007_199_254_740_991n)
  .transform(Number);
const source = z
  .object({
    platform: z.enum(["x", "bluesky", "substack"]),
    account: z.string().min(1).max(512),
    post_id: z.string().min(1).max(1024),
    url: z.string().startsWith("https://").max(2048),
    created_at: z.string().max(64),
  })
  .strict();
const signedHeader = z
  .object({
    metadata: z
      .object({
        format: z.enum([
          "mdt.post.v3",
          "mdt.withdrawal.v2",
          "mdt.post.v4",
          "mdt.withdrawal.v3",
        ]),
        author: id,
        name: z.string().min(1),
        created_at: integer,
        nonce: z.string().regex(/^[0-9a-fA-F]{32}$/),
        reply_to: id.optional().transform((value) => value ?? null),
        source: source.optional().transform((value) => value ?? null),
        attachments: z
          .array(
            z
              .object({
                hash: id,
                name: z.string().min(1),
                mime: z
                  .string()
                  .max(128)
                  .regex(/^[a-zA-Z0-9/\-+._]+$/),
                size: integer,
              })
              .strict(),
          )
          .max(32),
        ai: z
          .array(
            z
              .object({
                provider: z.enum(["local", "claude", "codex", "unknown"]),
                model: z
                  .string()
                  .max(160)
                  .regex(/^[a-zA-Z0-9][a-zA-Z0-9._:+/-]*$/)
                  .refine(
                    (value) =>
                      !value.includes("..") &&
                      !/^(users|home|tmp|private|var)\//i.test(value),
                  )
                  .optional(),
                reported: z.boolean(),
                chat_history: z.string().optional(),
              })
              .strict()
              .refine((credit) => !credit.reported || !!credit.model),
          )
          .min(1)
          .max(8)
          .optional(),
        feedback: z
          .object({
            version: z
              .string()
              .refine((value) => encoder.encode(value).length <= 64),
            area: z
              .string()
              .refine((value) => encoder.encode(value).length <= 128),
            stack_trace: z.string().optional(),
          })
          .strict()
          .optional(),
        revision: z
          .object({ root: id, parents: z.array(id).min(1).max(8) })
          .strict()
          .optional(),
        withdrawal: z
          .object({ root: id, scope: z.literal("post") })
          .strict()
          .optional(),
      })
      .strict(),
  })
  .strict();

// Archived formats signed canonical JSON. A sealed header, a new document
// version or an unknown field must never enter this verification path.
const archived = z
  .object({
    metadata: signedHeader.shape.metadata
      .omit({ ai: true, feedback: true })
      .extend({
        format: z.enum(["mdt.post.v1", "mdt.post.v2", "mdt.withdrawal.v1"]),
        created_at: z.number().int().positive(),
        reply_to: id.nullable(),
        source: source.nullable(),
        attachments: z
          .array(
            signedHeader.shape.metadata.shape.attachments.element.extend({
              size: z.number().int().nonnegative(),
            }),
          )
          .max(32),
      }),
    id,
    signature: z.string().regex(/^[0-9a-f]{128}$/),
    body: z.string(),
  })
  .strict();

export function canonical(value: unknown): string {
  if (value === null || typeof value !== "object") return JSON.stringify(value);
  if (Array.isArray(value)) return `[${value.map(canonical).join(",")}]`;
  return `{${Object.keys(value)
    .sort()
    .map(
      (key) =>
        `${JSON.stringify(key)}:${canonical((value as Record<string, unknown>)[key])}`,
    )
    .join(",")}}`;
}
const suite = encoder.encode("MDP1");
const keysLength = 32 + 1312;
const headerLength = 4 + 32 + 1 + 32;
const certLength = headerLength + 64 + 2420;
const fixedLength = keysLength + certLength + 16;
const maxProofLength = Math.ceil(((fixedLength + 7 * 32) * 4) / 3);
const hex = (bytes: Uint8Array) =>
  Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
function concat(...parts: Uint8Array[]) {
  const out = new Uint8Array(parts.reduce((n, part) => n + part.length, 0));
  let offset = 0;
  for (const part of parts) {
    out.set(part, offset);
    offset += part.length;
  }
  return out;
}
async function hash(...parts: Uint8Array[]) {
  return new Uint8Array(
    await crypto.subtle.digest("SHA-256", concat(...parts)),
  );
}

function decodeBase64Url(encoded: string) {
  if (!/^[A-Za-z0-9_-]+$/.test(encoded))
    throw new Error("Invalid MDT signature encoding");
  const standard = encoded.replaceAll("-", "+").replaceAll("_", "/");
  const binary = atob(standard);
  if (btoa(binary).replace(/=+$/, "") !== standard)
    throw new Error("Noncanonical MDT signature");
  return Uint8Array.from(binary, (c) => c.charCodeAt(0));
}

// A portable proof selects exactly one of at most 128 leaves (seven siblings).
function decodeProof(encoded: string) {
  if (encoded.length < Math.ceil((fixedLength * 4) / 3))
    throw new Error("Invalid MDT proof encoding");
  const proof = decodeBase64Url(encoded);
  if ((proof.length - fixedLength) % 32 !== 0)
    throw new Error("Invalid MDT proof length");
  return proof;
}

// RFC 9162 split. Skipped subtrees are serialized left-to-right. For a
// left-hand leaf, its right sibling is last. For a right-hand leaf, left is first.
async function root(
  id: Uint8Array,
  count: number,
  index: number,
  witness: Uint8Array,
): Promise<Uint8Array> {
  if (count === 1) {
    if (witness.length) throw new Error("Unused subtree hashes");
    return hash(Uint8Array.of(0), id);
  }
  if (witness.length < 32) throw new Error("Missing subtree hash");
  const split = 2 ** Math.floor(Math.log2(count - 1));
  const branch = Uint8Array.of(1);
  return index < split
    ? hash(
        branch,
        await root(id, split, index, witness.subarray(0, -32)),
        witness.subarray(-32),
      )
    : hash(
        branch,
        witness.subarray(0, 32),
        await root(id, count - split, index - split, witness.subarray(32)),
      );
}

async function verifyProof(post: WebPost, id: Uint8Array) {
  const proof = decodeProof(post.signature);
  const ed = proof.subarray(0, 32);
  const pq = proof.subarray(32, keysLength);
  const cert = proof.subarray(keysLength, keysLength + certLength);
  const header = cert.subarray(0, headerLength);
  const count = header[36];
  const mask = BigInt(
    "0x" + hex(proof.subarray(keysLength + certLength, fixedLength)),
  );
  if (
    !suite.every((byte, i) => byte === header[i]) ||
    count < 1 ||
    count > 128 ||
    !mask ||
    mask >= 1n << BigInt(count) ||
    (mask & (mask - 1n)) !== 0n
  )
    throw new Error("Invalid MDT batch or leaf selection");
  const author = await hash(
    encoder.encode("MDT author v1\0"),
    suite,
    ed,
    await hash(pq),
  );
  if (
    hex(author) !== post.metadata.author ||
    hex(header.subarray(4, 36)) !== post.metadata.author
  )
    throw new Error("Signing keys do not match this author");
  const expected = await root(
    id,
    count,
    mask.toString(2).length - 1,
    proof.subarray(fixedLength),
  );
  if (hex(expected) !== hex(header.subarray(37)))
    throw new Error("This document does not belong to the signed batch");
  const message = concat(encoder.encode("MDT document batch v1\0"), header);
  const signature = cert.subarray(headerLength, headerLength + 64);
  verifyEd25519(signature, message, ed);
  if (!ml_dsa44.verify(cert.subarray(headerLength + 64), message, pq))
    throw new Error("This post’s author signature is invalid");
}

function verifyEd25519(
  signature: Uint8Array,
  message: Uint8Array,
  ed: Uint8Array,
) {
  // Reject small-order or mixed-order points before cofactored verification.
  const points = [ed, signature.subarray(0, 32)].map((bytes) =>
    ed25519.Point.fromBytes(bytes, false),
  );
  if (
    points.some((point) => point.isSmallOrder() || !point.isTorsionFree()) ||
    !ed25519.verify(signature, message, ed, { zip215: false })
  )
    throw new Error("This post’s author signature is invalid");
}

// Site profiles use Identity::sign control messages. The signature binds
// the Ed25519 key and ML-DSA key digest to the v4 author commitment.
export async function verifyBytes(
  author: string,
  signature: string,
  payload: Uint8Array,
) {
  if (typeof signature !== "string" || signature.length !== 171)
    throw new Error("Invalid control signature length");
  const raw = decodeBase64Url(signature);
  const ed = raw.subarray(0, 32);
  const commitment = await hash(
    encoder.encode("MDT author v1\0"),
    suite,
    ed,
    raw.subarray(32, 64),
  );
  if (hex(commitment) !== author)
    throw new Error("Control signature keys do not match the author");
  verifyEd25519(
    raw.subarray(64),
    concat(encoder.encode("MDT control v1\0"), commitment, payload),
    ed,
  );
}

function verifyArchivedSignature(
  author: string,
  signature: string,
  payload: Uint8Array,
) {
  if (!/^[0-9a-f]{128}$/.test(signature) || !/^[0-9a-f]{64}$/.test(author))
    throw new Error("Invalid signature encoding");
  const bytes = (hex: string) =>
    Uint8Array.from(hex.match(/../g)!, (pair) => parseInt(pair, 16));
  verifyEd25519(bytes(signature), payload, bytes(author));
}

async function verifyArchived(post: WebPost) {
  const { metadata, body, id, signature } = archived.parse(post);
  validateContent(post);
  if (
    metadata.format === "mdt.post.v1" &&
    (metadata.attachments.length > 8 ||
      (!metadata.source && encoder.encode(body).length > 16 * 1024))
  )
    throw new Error("Invalid archived document size");
  if (metadata.revision && metadata.format !== "mdt.post.v2")
    throw new Error("Invalid archived revision");
  const domain = {
    "mdt.post.v1": "MDT signed post v1\0",
    "mdt.post.v2": "MDT signed post v2\0",
    "mdt.withdrawal.v1": "MDT signed withdrawal v1\0",
  }[metadata.format];
  const message = encoder.encode(domain + canonical({ metadata, body }));
  if (message.length > 299 * 1024 || hex(await hash(message)) !== id)
    throw new Error("Archived document does not match its content ID");
  verifyArchivedSignature(metadata.author, signature, message);
  return "Archived · Ed25519" as const;
}

/** Preserve the signed TOML bytes; do not serialize the metadata projection. */
export function fileBytes(post: WebPost): string {
  if (typeof post.header !== "string")
    throw new Error("Expected a sealed document");
  return `+++\nsignature = "${post.signature}"\n${post.header}+++\n${post.body}`;
}
export async function verify(post: WebPost) {
  const format = post.metadata.format;
  if (
    format === "mdt.post.v1" ||
    format === "mdt.post.v2" ||
    format === "mdt.withdrawal.v1"
  )
    return verifyArchived(post);
  // Unsupported versions and invalid hybrid proofs fail without retry.

  if (
    typeof post.header !== "string" ||
    typeof post.body !== "string" ||
    /[\uD800-\uDFFF]/u.test(post.header) ||
    /[\uD800-\uDFFF]/u.test(post.body) ||
    encoder.encode(post.header).length > 16 * 1024 ||
    !post.header.endsWith("\n") ||
    typeof post.signature !== "string" ||
    post.signature.length > maxProofLength ||
    typeof post.id !== "string" ||
    !/^[0-9a-f]{64}$/.test(post.id)
  )
    throw new Error("Invalid sealed MDT file");
  // Integer preservation rejects TOML floats masquerading as integer fields.
  const metadata = signedHeader.parse(
    parse(post.header, {
      integersAsBigInt: true,
      unsafeKeyBehaviour: "throw",
      maxDepth: 32,
    }),
  ).metadata;
  if (canonical(metadata) !== canonical(post.metadata))
    throw new Error("Metadata differs from the signed header");
  validateContent(post);
  // The first sealed format included the Ed25519 signature in its ID.
  // Only the signed format selects the suite, never a failed hybrid check.
  if (
    metadata.format === "mdt.post.v3" ||
    metadata.format === "mdt.withdrawal.v2"
  ) {
    const sealed = encoder.encode(fileBytes(post));
    if (
      byteLength(post.header) + 144 > 16 * 1024 ||
      sealed.length > 300 * 1024 ||
      byteLength(JSON.stringify(post)) > 300 * 1024
    )
      throw new Error("Archived document exceeds the file or wire limit");
    if (hex(await hash(sealed)) !== post.id)
      throw new Error("Archived file does not match the document ID");
    const payload = encoder.encode(
      `MDT signed file v1\0+++\n${post.header}+++\n${post.body}`,
    );
    verifyArchivedSignature(metadata.author, post.signature, payload);
    return "Archived · Ed25519" as const;
  }
  // Reserve room for a full-depth archive proof, even at publication.
  const file = encoder.encode(`+++\n${post.header}+++\n${post.body}`);
  if (
    file.length + maxProofLength + 'signature = ""\n'.length > 300 * 1024 ||
    byteLength(JSON.stringify(post)) - post.signature.length + maxProofLength >
      300 * 1024
  )
    throw new Error("Document exceeds the file or wire limit");
  const digest = await hash(file);
  if (hex(digest) !== post.id)
    throw new Error("Document bytes do not match the document ID");
  await verifyProof(post, digest);
  return "Ed25519 + ML-DSA-44" as const;
}

const byteLength = (text: string) => encoder.encode(text).length;
function validateContent(post: WebPost) {
  const { metadata } = post;
  if (
    (metadata.ai?.reduce(
      (total, credit) => total + byteLength(credit.chat_history ?? ""),
      0,
    ) ?? 0) >
      12 * 1024 ||
    !metadata.name.trim() ||
    byteLength(metadata.name) > 80 ||
    /[\0\n\r]/.test(metadata.name) ||
    metadata.created_at === 0 ||
    (metadata.source &&
      (byteLength(metadata.source.account) > 512 ||
        byteLength(metadata.source.post_id) > 1024 ||
        byteLength(metadata.source.url) > 2048 ||
        byteLength(metadata.source.created_at) > 64)) ||
    byteLength(post.body) > 256 * 1024 ||
    post.body.includes("\0") ||
    (!metadata.withdrawal &&
      !post.body.trim() &&
      !metadata.attachments.length) ||
    metadata.attachments.some(
      (a) =>
        byteLength(a.name) > 255 ||
        /[/\\\0\r\n]/.test(a.name) ||
        !a.mime.includes("/") ||
        a.size > 50 * 1024 * 1024,
    ) ||
    new Set(metadata.attachments.map((a) => a.hash)).size !==
      metadata.attachments.length ||
    metadata.attachments.reduce((sum, a) => sum + a.size, 0) > 100 * 1024 * 1024
  )
    throw new Error("Invalid signed metadata or body");
  const withdrawal = metadata.withdrawal;
  if (
    ["mdt.withdrawal.v1", "mdt.withdrawal.v2", "mdt.withdrawal.v3"].includes(
      metadata.format,
    ) !== Boolean(withdrawal) ||
    (withdrawal &&
      (withdrawal.root === post.id ||
        metadata.ai ||
        metadata.feedback ||
        metadata.revision ||
        metadata.source ||
        metadata.reply_to ||
        metadata.attachments.length ||
        byteLength(post.body) > 4096))
  )
    throw new Error("Invalid signed withdrawal metadata");
  const revision = metadata.revision;
  if (
    revision &&
    (revision.root === post.id ||
      revision.parents.some(
        (parent, index) =>
          parent === post.id ||
          (index > 0 && revision.parents[index - 1] >= parent),
      ))
  )
    throw new Error("Invalid signed revision metadata");
}
