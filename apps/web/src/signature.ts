import type { Post } from "../../desktop/src/types";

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
export async function verify(post: Post) {
  const withdrawal = post.metadata.withdrawal;
  const isWithdrawal = post.metadata.format === "mdt.withdrawal.v1";
  const version =
    post.metadata.format === "mdt.post.v1"
      ? 1
      : post.metadata.format === "mdt.post.v2"
        ? 2
        : isWithdrawal
          ? 1
          : undefined;
  if (!version) throw new Error("Unsupported MDT document format");
  if (
    isWithdrawal !== (withdrawal !== undefined) ||
    withdrawal === null ||
    (withdrawal &&
      (withdrawal.scope !== "post" ||
        !/^[0-9a-f]{64}$/.test(withdrawal.root) ||
        withdrawal.root === post.id ||
        post.metadata.revision ||
        post.metadata.source ||
        post.metadata.reply_to ||
        post.metadata.attachments.length ||
        new TextEncoder().encode(post.body).length > 4096))
  )
    throw new Error("Invalid signed withdrawal metadata");
  const revision = post.metadata.revision;
  if (
    revision &&
    (version !== 2 ||
      !/^[0-9a-f]{64}$/.test(revision.root) ||
      revision.root === post.id ||
      !Array.isArray(revision.parents) ||
      revision.parents.length < 1 ||
      revision.parents.length > 8 ||
      revision.parents.some(
        (id, index) =>
          !/^[0-9a-f]{64}$/.test(id) ||
          id === post.id ||
          (index > 0 && revision.parents[index - 1] >= id),
      ))
  )
    throw new Error("Invalid signed revision metadata");
  const payload = new TextEncoder().encode(
    `MDT signed ${isWithdrawal ? "withdrawal" : "post"} v${version}\0${canonical({ metadata: post.metadata, body: post.body })}`,
  );
  const digest = await crypto.subtle.digest("SHA-256", payload);
  const id = Array.from(new Uint8Array(digest), (byte) =>
    byte.toString(16).padStart(2, "0"),
  ).join("");
  if (id !== post.id)
    throw new Error("This post does not match its content ID");
  await verifyBytes(post.metadata.author, post.signature, payload);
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
