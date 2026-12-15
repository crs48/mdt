import { createHash } from "node:crypto";
import {
  mkdir,
  writeFile,
  readFile,
  rm,
  rename,
  mkdtemp,
} from "node:fs/promises";
import {
  readProfile,
  loadPosts,
  readMedia,
  mediaPath,
  siteURL,
} from "./content.mjs";
import { render, routes, feed, assets } from "./render.mjs";
import { dirname, join } from "node:path";

const signed = await readProfile();
const profile = signed.profile;
const staging = await mkdtemp(".mdt-build-");
async function put(name, value) {
  const path = join(staging, name);
  await mkdir(dirname(path), { recursive: true });
  await writeFile(path, value);
}

async function build() {
  const hash = createHash("sha256");
  for (const [file, asset] of assets) {
    const bytes = await readFile(asset.path);
    hash.update(bytes);
    await put(file, bytes);
  }
  const version = hash.digest("hex").slice(0, 12);
  // The live deployment routes requests through the Node handler.
  if (profile.settings.hosting === "live") return;
  const posts = await loadPosts(profile);
  await put(".nojekyll", "");
  await put("profile.json", JSON.stringify(signed));
  if (profile.settings.avatar)
    await put(
      "avatar.jpg",
      Buffer.from(profile.settings.avatar.split(",")[1], "base64"),
    );
  const copied = new Set();
  let total = 0;
  for (const post of posts) {
    await put("p/" + post.id + "/post.json", JSON.stringify(post));
    for (const item of post.metadata.attachments) {
      const name = mediaPath(item);
      if (copied.has(name)) continue;
      total += item.size;
      if (total > 512 * 1024 * 1024) throw Error("Site media exceeds 512 MiB");
      const bytes = await readMedia(profile, item);
      await put(mediaPath(item), bytes);
      copied.add(mediaPath(item));
    }
  }
  for (const path of routes(profile, posts)) {
    if (!path || path.endsWith("/"))
      await put(path + "index.html", render(profile, posts, path, { version }));
  }
  await put("feed.xml", feed(profile, posts));
  console.log("Built", posts.length, "signed posts at", siteURL(profile));
}

try {
  await build();
  await rm("dist", { recursive: true, force: true });
  await rename(staging, "dist");
} finally {
  await rm(staging, { recursive: true, force: true });
}
