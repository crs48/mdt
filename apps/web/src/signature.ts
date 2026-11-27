import type { Post } from "../../desktop/src/types";

function canonical(value: unknown): string {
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
  const payload = new TextEncoder().encode(
    `MDT signed post v1\0${canonical({ metadata: post.metadata, body: post.body })}`,
  );
  const digest = await crypto.subtle.digest("SHA-256", payload);
  const id = Array.from(new Uint8Array(digest), (byte) =>
    byte.toString(16).padStart(2, "0"),
  ).join("");
  if (id !== post.id)
    throw new Error("This post does not match its content ID");
  const key = await crypto.subtle.importKey(
    "raw",
    fromHex(post.metadata.author),
    { name: "Ed25519" },
    false,
    ["verify"],
  );
  if (
    !(await crypto.subtle.verify(
      "Ed25519",
      key,
      fromHex(post.signature),
      payload,
    ))
  )
    throw new Error("This post’s author signature is invalid");
}
