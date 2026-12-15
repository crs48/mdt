import { readFile } from "node:fs/promises";
import {
  readProfile,
  loadPosts,
  readMedia,
  mediaPath,
  siteURL,
} from "../content.mjs";
import { render, feed, routes, assets } from "../render.mjs";

// Each process shares one bounded tracker read across visitors and feed polls.
let pending;
let expires = 0;
async function current() {
  if (!pending || Date.now() >= expires) {
    expires = Infinity;
    pending = readProfile()
      .then(async (signed) => {
        const posts = await loadPosts(signed.profile);
        const paths = new Set(routes(signed.profile, posts));
        const media = new Map(
          posts.flatMap((p) =>
            p.metadata.attachments.map((a) => [mediaPath(a), a]),
          ),
        );
        return { signed, posts, paths, media };
      })
      .finally(() => {
        expires = Date.now() + 10000;
      });
  }
  return pending;
}

export default async function site(req, res) {
  function send(type, body, status = 200) {
    res.setHeader("Content-Type", type);
    res.setHeader("X-Content-Type-Options", "nosniff");
    res.setHeader("Cache-Control", "no-store");
    res.statusCode = status;
    res.end(req.method === "HEAD" ? undefined : body);
  }
  if (req.method !== "GET" && req.method !== "HEAD")
    return send("text/plain", "Method not allowed", 405);
  try {
    const url = new URL(req.url, "http://localhost");
    const { signed, posts, paths, media } = await current();
    const p = signed.profile;
    const prefix = new URL(siteURL(p)).pathname;
    let route = url.pathname.slice(
      url.pathname.startsWith(prefix) ? prefix.length : 1,
    );
    if (
      ["/api/site", "/api/site/"].includes(url.pathname) &&
      url.searchParams.has("route")
    ) {
      route = url.searchParams.get("route");
      if (paths.has(route + "/")) route += "/";
    }
    if (route.endsWith("index.html")) route = route.slice(0, -10);
    if (route === "latest.json")
      return send(
        "application/json",
        JSON.stringify({ stamp: posts.map((p) => p.id).join(".") }),
      );
    if (media.has(route)) {
      const item = media.get(route);
      const bytes = await readMedia(p, item);
      if (mediaPath(item).endsWith(".bin")) {
        res.setHeader("Content-Disposition", "attachment");
        return send("application/octet-stream", bytes);
      }
      return send(item.mime, bytes);
    }
    if (!paths.has(route)) {
      if (paths.has(route + "/")) {
        res.writeHead(308, { location: prefix + route + "/" });
        return res.end();
      }
      return send("text/plain", "Page not found", 404);
    }
    if (route === "profile.json")
      return send("application/json", JSON.stringify(signed));
    if (route === "avatar.jpg")
      return send(
        "image/jpeg",
        Buffer.from(p.settings.avatar.split(",")[1], "base64"),
      );
    const asset = assets.get(route);
    if (asset) return send(asset.type, await readFile(asset.path));
    if (route === "feed.xml")
      return send("application/rss+xml; charset=utf-8", feed(p, posts));
    if (route.endsWith("/post.json"))
      return send(
        "application/json",
        JSON.stringify(posts.find((post) => post.id === route.split("/")[1])),
      );
    send(
      "text/html; charset=utf-8",
      render(p, posts, route, { live: p.settings.hosting === "live" }),
    );
  } catch (error) {
    console.error("Site unavailable:", error.message);
    send(
      "text/plain",
      "This site is temporarily unavailable. Please try again shortly.",
      503,
    );
  }
}
