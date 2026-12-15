// Run after cargo build -p mdt-cli and npm ci --prefix apps/site.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import {
  mkdtempSync,
  readFileSync,
  rmSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const cwd = process.cwd();
const dir = mkdtempSync(join(tmpdir(), "mdt-website-"));
const profile = join(dir, "author");
const site = join(dir, "site");
const config = join(dir, "config.json");
const cli = resolve(
  process.env.MDT_CLI ||
    process.env.MDT_BIN ||
    join(process.env.CARGO_TARGET_DIR || "target", "debug", "mdt"),
);
const read = (name) => readFileSync(join(site, name), "utf8");
const originalFetch = globalThis.fetch;
const now = Date.now;
function mdt(args, input) {
  return JSON.parse(
    execFileSync(cli, ["--profile", profile, ...args], {
      encoding: "utf8",
      env: { ...process.env, MDT_EPHEMERAL_PROFILE: profile },
      input,
    }),
  ).data;
}
function publish(hosting) {
  writeFileSync(
    config,
    JSON.stringify({
      hosting,
      bio: "A & B",
      about: "A **tiny** site.",
      recommendations: [
        {
          name: "Jo",
          note: "Read <this>!",
          url: "https://jo.example/",
          start: "https://jo.example/one",
        },
      ],
    }),
  );
  return mdt(["site", site, "--config", config]);
}
try {
  const post = mdt(
    ["post", "--literal", "--stdin"],
    "# First 🌱\n\n<script>oops()</script>\n\n[unsafe](javascript:alert(1))",
  ).post;
  // Circle creation requires a verified account. Reuse the offline signed fixture.
  const addressed = mdt([
    "ingest",
    "crates/mdt-core/tests/fixtures/sealed-circle-post.mdt",
  ]).post;
  assert.match(addressed.body, /^<!-- mdt\.audience /);
  assert.equal(publish("pages"), 1);
  symlinkSync(
    resolve("apps/site/node_modules"),
    join(site, "node_modules"),
    "junction",
  );
  process.chdir(site);
  process.env.SITE_URL = "https://reader.github.io/notes";
  process.env.MDT_TRACKER = "https://tracker.example";
  const build = () =>
    execFileSync(process.execPath, ["build.mjs"], { stdio: "pipe" });
  build();
  const html = read("dist/index.html");
  assert.match(html, /data-theme="mdt"/);
  assert.match(html, /style\.css\?v=[0-9a-f]{12}/);
  assert.equal(read("dist/inter.woff2").slice(0, 4), "wOF2");
  assert.match(html, /First 🌱/);
  assert.ok(!read("site-data/posts.json").includes(addressed.id));
  assert.doesNotMatch(html, /<script>oops|href="javascript:/);
  assert.match(html, /mdt:\/\/follow\//);
  assert.match(read("dist/people/index.html"), /Read &lt;this&gt;!/);
  assert.ok(
    read("dist/feed.xml").includes(
      "https://reader.github.io/notes/p/" + post.id + "/",
    ),
  );
  assert.ok(
    read("dist/p/" + post.id + "/index.html").includes("../../style.css"),
  );
  writeFileSync(
    "site-data/posts.json",
    JSON.stringify([{ ...post, body: "tampered" }]),
  );
  assert.throws(build, /document ID/);
  writeFileSync(
    "site-data/posts.json",
    JSON.stringify([
      { ...post, metadata: { ...post.metadata, name: "tampered" } },
    ]),
  );
  assert.throws(build, /differs from the signed header/);
  assert.equal(read("dist/index.html"), html);
  writeFileSync("site-data/posts.json", JSON.stringify([post]));
  const signed = JSON.parse(read("site-data/profile.json"));
  assert.equal(post.metadata.format, "mdt.post.v5");
  assert.equal(signed.profile.author, post.metadata.author);
  assert.match(signed.signature, /^[A-Za-z0-9_-]{171}$/);
  const swapped = Buffer.from(signed.signature, "base64url");
  swapped[32] ^= 1; // The ML-DSA key commitment belongs to the signed profile.
  writeFileSync(
    "site-data/profile.json",
    JSON.stringify({ ...signed, signature: swapped.toString("base64url") }),
  );
  assert.throws(build, /Control signature keys/);
  signed.profile.settings.bio = "forged";
  writeFileSync("site-data/profile.json", JSON.stringify(signed));
  assert.throws(build, /signature/);
  assert.equal(publish("live"), 0);
  assert.equal(read("site-data/posts.json"), "[]");
  const revision = mdt(
    ["revise", post.id, "-", "--idempotency-key", "edit"],
    "Current version",
  ).post;
  const { loadPosts, readMedia, mediaPath } = await import(
    pathToFileURL(join(site, "content.mjs"))
  );
  // A signed MIME claim alone cannot select an inline media type.
  const bytes = Buffer.from("A synthetic file that is not an image.");
  const attachment = {
    hash: createHash("sha256").update(bytes).digest("hex"),
    mime: "image/png",
    size: bytes.length,
  };
  const settings = { hosting: "live" };
  globalThis.fetch = async () => new Response(bytes);
  assert.deepEqual(await readMedia({ settings }, attachment), bytes);
  assert.equal(mediaPath(attachment), "media/" + attachment.hash + ".bin");
  globalThis.fetch = async () => new Response(new Uint8Array(bytes.length));
  await assert.rejects(readMedia({ settings }, attachment), /verification/);
  // Even when the selected author owns the circle post, omit it from the feed.
  globalThis.fetch = async () =>
    Response.json({ posts: [addressed], next: null });
  assert.deepEqual(
    await loadPosts({
      author: addressed.metadata.author,
      settings: { hosting: "live" },
    }),
    [],
  );
  let posts = [addressed, revision];
  let searches = 0;
  globalThis.fetch = async (url, options) => {
    assert.equal(url.origin, process.env.MDT_TRACKER);
    if (url.pathname === "/v1/posts/" + post.id) return Response.json(post);
    assert.equal(url.pathname, "/v1/search");
    assert.equal(JSON.parse(options.body).author, post.metadata.author);
    searches++;
    return Response.json({ posts, next: null });
  };
  const { default: serve } = await import(
    pathToFileURL(join(site, "api/site.mjs"))
  );
  async function get(url, status = 200) {
    const res = {
      setHeader() {},
      end(body) {
        this.body = body;
      },
    };
    await serve({ url, method: "GET" }, res);
    assert.equal(res.statusCode, status);
    return res.body;
  }
  const home = await get("/notes/");
  assert.match(home, /id="updates"/);
  assert.match(home, /Current version/);
  assert.equal(
    (await get("/notes/inter.woff2")).toString("ascii", 0, 4),
    "wOF2",
  );
  assert.ok(!home.includes(addressed.id));
  assert.match(await get("/api/site?route=people"), /Start here/);
  await get("/site-data/posts.json", 404);
  assert.equal(JSON.parse(await get("/latest.json")).stamp, revision.id);
  assert.equal(searches, 1);
  posts = [];
  Date.now = () => now() + 11000;
  assert.equal(JSON.parse(await get("/latest.json")).stamp, "");
  assert.doesNotMatch(await get("/notes/"), /Current version/);
  assert.equal(searches, 2);
  console.log(
    "Static export, subpaths, signatures, recommendations, live updates and removal passed.",
  );
} finally {
  Date.now = now;
  globalThis.fetch = originalFetch;
  process.chdir(cwd);
  rmSync(dir, { recursive: true, force: true });
}
