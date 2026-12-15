import { canPreview } from "./verified-media.ts";
import { createHash } from "node:crypto";
import { readFile, stat } from "node:fs/promises";
import { canonical, maxFile, verify, verifyBytes } from "./signature.ts";

const id = /^[0-9a-f]{64}$/;
const tracker = new URL(process.env.MDT_TRACKER || "https://tracker.mdt.sh");
if (
  tracker.protocol !== "https:" &&
  !["localhost", "127.0.0.1"].includes(tracker.hostname)
)
  throw Error("Use an HTTPS tracker");

async function local(name, max) {
  const path = "site-data/" + name;
  if ((await stat(path)).size > max) throw Error("Oversized site data");
  return readFile(path);
}

export async function readProfile() {
  const signed = JSON.parse(await local("profile.json", 1024 * 1024));
  const p = signed.profile;
  if (p.format !== "mdt.site/1" || !id.test(p.author) || p.posts.length > 200)
    throw Error("Invalid site profile");
  await verifyBytes(
    p.author,
    signed.signature,
    new TextEncoder().encode("MDT public site v1\0" + canonical(p)),
  );
  return signed;
}

async function request(path, limit, body) {
  const response = await fetch(new URL(path, tracker), {
    redirect: "error",
    signal: AbortSignal.timeout(10000),
    ...(body && {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body),
    }),
  });
  if (!response.ok) throw Error("Tracker returned " + response.status);
  const chunks = [];
  let bytes = 0;
  for await (const chunk of response.body) {
    bytes += chunk.length;
    if (bytes > limit) throw Error("Tracker response exceeded size limit");
    chunks.push(chunk);
  }
  return Buffer.concat(chunks);
}

function eligible(post, author) {
  const m = post.metadata;
  return (
    m.format === "mdt.post.v5" &&
    m.author === author &&
    !m.source &&
    !m.reply_to &&
    !m.withdrawal &&
    !post.body.startsWith("<!-- mdt.audience ") &&
    !/^\[(Like|Repost|Bookmark)\]\(mdt:\/\/post\//.test(post.body)
  );
}

async function check(post, author) {
  await verify(post);
  if (
    !eligible(post, author) ||
    !Number.isSafeInteger(post.metadata.created_at) ||
    post.metadata.created_at < 0 ||
    post.metadata.created_at > 8640000000000 ||
    post.metadata.attachments.length > 32 ||
    post.metadata.attachments.some(
      (a) =>
        !id.test(a.hash) ||
        !Number.isSafeInteger(a.size) ||
        a.size < 0 ||
        a.size > 50 * 1024 * 1024,
    )
  )
    throw Error("Unexpected site document");
}

export async function loadPosts(profile) {
  if (profile.settings.hosting === "pages") {
    const posts = JSON.parse(await local("posts.json", 17 * 1024 * 1024));
    if (posts.length !== profile.posts.length)
      throw Error("Snapshot length mismatch");
    for (const [i, post] of posts.entries()) {
      if (post.id !== profile.posts[i])
        throw Error("Snapshot content mismatch");
      await check(post, profile.author);
    }
    return posts;
  }
  const posts = new Map();
  let cursor;
  const author = profile.author;
  for (let page = 0; page < 12 && posts.size < 200; page++) {
    const result = JSON.parse(
      await request("/v1/search", 600 * 1024, { author, cursor, limit: 50 }),
    );
    if (!Array.isArray(result.posts) || result.posts.length > 50)
      throw Error("Invalid tracker page");
    for (const post of result.posts) {
      if (!eligible(post, author)) continue;
      await check(post, author);
      if (post.metadata.revision) {
        // A head may inherit its audience from a root absent from search.
        const root = post.metadata.revision.root;
        const original = JSON.parse(
          await request("/v1/posts/" + root, maxFile),
        );
        await verify(original);
        if (
          original.id !== root ||
          original.metadata.revision ||
          !eligible(original, author)
        )
          continue;
      }
      posts.set(post.id, post);
      if (posts.size === 200) break;
    }
    cursor = result.next;
    if (!cursor) break;
  }
  return [...posts.values()];
}

const types = new Map([
  ["image/jpeg", "jpg"],
  ["image/png", "png"],
  ["image/webp", "webp"],
  ["audio/mpeg", "mp3"],
  ["audio/ogg", "ogg"],
  ["video/mp4", "mp4"],
  ["video/webm", "webm"],
]);

// Keep the signed manifest untouched when a static build needs to produce
// a generic download instead of an inline preview.
const downloads = new WeakSet();
export function mediaPath(attachment) {
  if (downloads.has(attachment)) return "media/" + attachment.hash + ".bin";
  return (
    "media/" + attachment.hash + "." + (types.get(attachment.mime) || "bin")
  );
}

export async function readMedia(profile, item) {
  if (!id.test(item.hash)) throw Error("Invalid media ID");
  const bytes =
    profile.settings.hosting === "pages"
      ? await local(item.hash, item.size)
      : await request("/v1/media/" + item.hash, item.size);
  if (
    bytes.length !== item.size ||
    createHash("sha256").update(bytes).digest("hex") !== item.hash
  )
    throw Error("Attachment failed verification");
  if (!canPreview(bytes, item.mime)) downloads.add(item);
  return bytes;
}

export function siteURL(profile) {
  const base = new URL(
    profile.settings.url || process.env.SITE_URL || "http://localhost:3000/",
  );
  if (
    base.protocol !== "https:" &&
    !["localhost", "127.0.0.1"].includes(base.hostname)
  )
    throw Error("Use an HTTPS site URL");
  return base.href.replace(/\/+$/, "") + "/";
}
