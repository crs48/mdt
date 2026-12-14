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
import { render, routes, feed } from "./render.mjs";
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
  for (const file of ["style.css", "browser.js"])
    await put(file, await readFile(file));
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
  for (const path of routes(profile, posts)) {
    if (!path || path.endsWith("/"))
      await put(path + "index.html", render(profile, posts, path));
  }
  await put("feed.xml", feed(profile, posts));
  const copied = new Set();
  let total = 0;
  for (const post of posts) {
    await put("p/" + post.id + "/post.json", JSON.stringify(post));
    for (const item of post.metadata.attachments) {
      const name = mediaPath(item);
      if (copied.has(name)) continue;
      total += item.size;
      if (total > 512 * 1024 * 1024) throw Error("Site media exceeds 512 MiB");
      await put(name, await readMedia(profile, item));
      copied.add(name);
    }
  }
  console.log("Built", posts.length, "signed posts at", siteURL(profile));
}

try {
  await build();
  await rm("dist", { recursive: true, force: true });
  await rename(staging, "dist");
} finally {
  await rm(staging, { recursive: true, force: true });
}
