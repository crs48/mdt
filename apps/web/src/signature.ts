import { parse } from "smol-toml";
import { z } from "zod";
import type { Post } from "../../desktop/src/types";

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
        format: z.enum(["mdt.post.v3", "mdt.withdrawal.v2"]),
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
function fromHex(value: string): Uint8Array<ArrayBuffer> {
  if (!/^(?:[0-9a-f]{2})+$/.test(value))
    throw new Error("Invalid signature encoding");
  return Uint8Array.from(value.match(/../g)!, (value) => parseInt(value, 16));
}
/** Preserve the signed TOML bytes; do not serialize the metadata projection. */
export function fileBytes(post: Post): string {
  return `+++\nsignature = "${post.signature}"\n${post.header}+++\n${post.body}`;
}
export async function verify(post: Post) {
  if (
    typeof post.header !== "string" ||
    typeof post.body !== "string" ||
    /[\uD800-\uDFFF]/u.test(post.header) ||
    /[\uD800-\uDFFF]/u.test(post.body) ||
    encoder.encode(post.header).length + 144 > 16 * 1024 ||
    !post.header.endsWith("\n") ||
    !/^[0-9a-f]{128}$/.test(post.signature) ||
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
  const byteLength = (text: string) => encoder.encode(text).length;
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
    (metadata.format === "mdt.withdrawal.v2") !== Boolean(withdrawal) ||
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
  const file = encoder.encode(fileBytes(post));
  if (file.length > 300 * 1024 || byteLength(JSON.stringify(post)) > 300 * 1024)
    throw new Error("Document exceeds the file or wire limit");
  const digest = await crypto.subtle.digest("SHA-256", file);
  const actual = Array.from(new Uint8Array(digest), (byte) =>
    byte.toString(16).padStart(2, "0"),
  ).join("");
  if (actual !== post.id)
    throw new Error("File bytes do not match the document ID");
  const payload = encoder.encode(
    `MDT signed file v1\0+++\n${post.header}+++\n${post.body}`,
  );
  await verifyBytes(metadata.author, post.signature, payload);
}

export async function verifyBytes(
  author: string,
  signature: string,
  payload: Uint8Array<ArrayBuffer>,
) {
  const key = await crypto.subtle.importKey(
    "raw",
    fromHex(author),
    { name: "Ed25519" },
    false,
    ["verify"],
  );
  if (
    !(await crypto.subtle.verify("Ed25519", key, fromHex(signature), payload))
  )
    throw new Error("This post’s author signature is invalid");
}
