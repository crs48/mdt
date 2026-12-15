import MarkdownIt from "markdown-it";
import { mediaPath, siteURL } from "./content.mjs";

const md = new MarkdownIt({ html: false, linkify: true, maxNesting: 24 });
const esc = (value) => md.utils.escapeHtml(String(value));
const web = (value) => {
  try {
    const url = new URL(value);
    if (url.protocol === "https:" && !url.username && !url.password)
      return esc(url.href);
  } catch {}
  throw Error("Invalid site link");
};
// Media comes only from the verified attachment manifest. Ignore embedded
// HTML and arbitrary Markdown images, including tracking pixels.
md.renderer.rules.image = (tokens, i) => esc(tokens[i].content);
md.validateLink = (url) => /^(https?:\/\/|mailto:|#)/i.test(url);

const clean = (body) =>
  body
    .replace(
      /^\[Quote\]\(mdt:\/\/post\/([a-f0-9]{64})\)\n\n/,
      "[Quoted post](https://tracker.mdt.sh/p/$1)\n\n",
    )
    .replace(
      /^(?:\[Quoted post\][^\n]*\n\n)?<!--mdt-display:.*?-->\n\n/,
      (prefix) => prefix.replace(/<!--mdt-display:.*?-->\n\n/, ""),
    )
    .replace(/!?\[[^\]]*\]\(media\/[a-f0-9]{64}\)/g, "")
    .trim();
const label = (post) =>
  clean(post.body)
    .split("\n")[0]
    .replace(/^#+\s+/, "")
    .slice(0, 100) ||
  post.metadata.attachments[0]?.name ||
  "Post";
const date = (post) => new Date(post.metadata.created_at * 1000);
const root = (post) => post.metadata.revision?.root || post.id;
const path = (post) => "p/" + post.id + "/";
const isClip = (p) =>
  p.metadata.attachments.some(
    (a) => a.mime.startsWith("video/") || a.mime.startsWith("audio/"),
  );

export function feed(profile, posts) {
  const url = siteURL(profile);
  return `<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0"><channel>
<title>${esc(profile.name)}</title><link>${esc(url)}</link>
<description>${esc(profile.settings.bio || profile.name)}</description>
${posts
  .map(
    (
      p,
    ) => `<item><title>${esc(label(p))}</title><link>${esc(url + path(p))}</link>
<guid isPermaLink="false">${root(p)}</guid><pubDate>${date(p).toUTCString()}</pubDate>
<description>${esc(md.render(clean(p.body)))}</description></item>`,
  )
  .join("\n")}
</channel></rss>`;
}

function follow(author, name) {
  return `mdt://follow/${author}?name=${esc(encodeURIComponent(name))}`;
}

// Both the standalone build and the live handler serve the same local assets.
export const assets = new Map([
  ["style.css", { type: "text/css", path: "style.css" }],
  ["browser.js", { type: "text/javascript", path: "browser.js" }],
  [
    "inter.woff2",
    {
      type: "font/woff2",
      path: new URL(
        import.meta
          .resolve("@fontsource-variable/inter/files/inter-latin-wght-normal.woff2"),
      ),
    },
  ],
  [
    "inter-license.txt",
    {
      type: "text/plain",
      path: new URL(import.meta.resolve("@fontsource-variable/inter/LICENSE")),
    },
  ],
]);

const glyphs = {
  home: "M3 10 12 3l9 7v10a1 1 0 0 1-1 1h-5v-8H9v8H4a1 1 0 0 1-1-1Z",
  person: "M16 8a4 4 0 1 1-8 0 4 4 0 1 1 8 0ZM4 21a8 7 0 0 1 16 0",
  people:
    "M14 8a4 4 0 1 1-8 0 4 4 0 1 1 8 0ZM2 21a8 7 0 0 1 16 0M17 4a4 4 0 0 1 0 8m2 3q3 1 3 6",
  clips: "M9 7v10l8-5ZM22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0Z",
  rss: "M4 4a16 16 0 0 1 16 16M4 10a10 10 0 0 1 10 10M6 18a1 1 0 1 1-2 0 1 1 0 1 1 2 0Z",
  follow:
    "M15 8A4 4 0 1 1 7 8a4 4 0 1 1 8 0ZM3 21a8 7 0 0 1 15-3m1-10v6m-3-3h6",
  signed: "M12 2 3 6v5c0 6 5 9 9 11 4-2 9-5 9-11V6ZM8 12l3 3 5-6",
  external: "M6 18 18 6M7 6h11v11",
  back: "M20 12H4m7-7-7 7 7 7",
  next: "M4 12h16m-7-7 7 7-7 7",
  pin: "M16 3l5 5-3 1-4 6v3L6 10h3l6-4ZM10 14l-7 7",
  link: "m10 13 4-4m-4 1 5-5a4 4 0 1 1 6 6l-4 4M7 9l-4 4a4 4 0 1 0 6 6l5-5",
  expand: "M14 4h6v6m0-6-7 7M4 14v6h6m-6 0 7-7",
  panel: "M4 4h16q1 0 1 1v14q0 1-1 1H4q-1 0-1-1V5q0-1 1-1Zm11 0v16",
  close: "M6 6l12 12M6 18 18 6",
  check: "M4 13l5 5L20 6",
};
function icon(name) {
  return `<svg class="icon" viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="${glyphs[name]}"/></svg>`;
}

const mark = `<svg class="mark" viewBox="0 0 24 24" aria-hidden="true"><path fill="currentColor" d="M2 19V5h4l6 7 6-7h4v14h-4v-8l-6 7-6-7v8z"/></svg>`;
function avatar(name, src) {
  if (src) return `<img class="avatar" src="${src}" alt="">`;
  const initials = name
    .trim()
    .split(/\s+/)
    .slice(0, 2)
    .map((n) => Array.from(n)[0])
    .join("")
    .toUpperCase();
  const tone = Array.from(name).reduce((n, c) => n + c.charCodeAt(0), 0) % 6;
  return `<span class="avatar tone-${tone}" aria-hidden="true">${esc(initials || "M")}</span>`;
}
function copyButton(href, label) {
  return `<button class="action copy" hidden data-copy="${href}" aria-label="${label}" title="${label}">${icon("link")}${icon("check")}</button>`;
}

function people(items) {
  return items
    .map(
      (r) => `<article class="person">
      ${avatar(r.name)}
      <div><h3>${r.url ? `<a href="${web(r.url)}">${esc(r.name)} ${icon("external")}</a>` : esc(r.name)}</h3>
      <p>${esc(r.note)}</p>
      <div class="person-actions">
      ${r.start ? `<a href="${web(r.start)}">Start here ${icon("external")}</a>` : ""}
      ${r.author ? `<a href="${follow(r.author, r.name)}">Follow in MDT</a>` : ""}</div>
      </div></article>`,
    )
    .join("");
}

function renderMedia(item, base) {
  const src = base + mediaPath(item);
  const name = esc(item.name);
  if (!src.endsWith(".bin")) {
    if (item.mime.startsWith("image/"))
      return `<img class="photo" loading="lazy" src="${src}" alt="${name}">`;
    const tag = item.mime.startsWith("video/") ? "video" : "audio";
    return `<${tag} controls preload="none" src="${src}" aria-label="${name}"></${tag}>`;
  }
  return `<a class="file" href="${src}" download="${name}">↓ ${name}</a>`;
}

function renderPost(post, base, profile, single) {
  const stamp = date(post);
  const body = clean(post.body);
  const preview = !single && body.length > 680;
  const href = single ? "./" : base + path(post);
  const text = preview
    ? body.slice(0, 640).replace(/\s+\S*$/u, "") + "…"
    : body;
  const heading = /^# ([^\n]+)(?:\n|$)/.exec(text);
  const pinned = profile.settings.pin === root(post);
  const dateLabel = stamp.toLocaleDateString("en-US", {
    month: "short",
    day: "numeric",
    year: "numeric",
    timeZone: "UTC",
  });
  const media = post.metadata.attachments;
  return `<article class="note"${pinned && !single ? " data-pinned" : ""}>
    ${avatar(profile.name, profile.settings.avatar && base + "avatar.jpg")}
    <div class="content">
      <div class="meta">
        <a class="byline" href="${base}">${esc(profile.name)}</a>
        <span>·</span><a href="${href}"><time datetime="${stamp.toISOString()}">${dateLabel}</time></a>
        ${pinned && !single ? `<span class="pin" title="Pinned">${icon("pin")}<span>Pinned</span></span>` : ""}
        <div class="actions">${copyButton(href, "Copy link to post")}
        ${single ? "" : `<a class="action read" href="${href}" title="Open post" aria-label="Open post">${icon("expand")}</a>`}</div>
      </div>
      ${heading ? `<h2><a href="${href}">${esc(heading[1])}</a></h2>` : ""}
      <div class="prose">${md.render(text.slice(heading?.[0].length ?? 0))}</div>
      ${(single ? media : media.slice(0, 1)).map((item) => renderMedia(item, base)).join("")}
      ${
        single
          ? `<a class="more" href="post.json" download>${icon("signed")} Download signed post</a>`
          : preview || media.length > 1
            ? `<a class="more" href="${href}">${preview ? "Keep reading" : "See all files"} ${icon("next")}</a>`
            : ""
      }
    </div>
  </article>`;
}

export function routes(profile, posts) {
  const s = profile.settings;
  const result = ["", "feed.xml", "profile.json", ...assets.keys()];
  if (s.avatar) result.push("avatar.jpg");
  if (s.recommendations.length) result.push("people/");
  if (s.about || s.links.length) result.push("about/");
  if (posts.some(isClip)) result.push("clips/");
  for (const post of posts) result.push(path(post), path(post) + "post.json");
  for (let i = 1; i * 10 < posts.length; i++)
    result.push("page/" + (i + 1) + "/");
  return result;
}

export function render(profile, posts, route, { live = false, version } = {}) {
  const cacheKey = version ? "?v=" + version : "";
  const { name, author, settings: s } = profile;
  const url = siteURL(profile);
  const base = "../".repeat(route.split("/").length - 1) || "./";
  const domain = new URL(url).hostname;
  const wordmark =
    domain === "localhost" || domain.endsWith("github.io") ? name : domain;
  const first = name.trim().split(/\s+/)[0];
  const single = posts.find((p) => path(p) === route);
  const page = route.startsWith("page/") ? Number(route.split("/")[1]) : 1;
  const home = route === "" || route.startsWith("page/");
  const picks = s.recommendations;
  const nav = [
    ["", "Home", "home"],
    ...(posts.some(isClip) ? [["clips/", "Clips", "clips"]] : []),
    ...(picks.length ? [["people/", "People", "people"]] : []),
    ...(s.about || s.links.length ? [["about/", "About", "person"]] : []),
  ];
  const [, section, glyph] = nav.find(([r]) => route === r) || nav[0];
  const title = single ? label(single) : section;
  const links = s.links
    .map(
      (l) =>
        `<a href="${web(l.url)}">${icon("link")}<span>${esc(l.label)}</span>${icon("external")}</a>`,
    )
    .join("");
  const panel = picks.length && route !== "people/";
  const stamp = posts.map((p) => p.id).join(".");
  const sorted = posts
    .slice()
    .sort((a, b) => Number(root(b) === s.pin) - Number(root(a) === s.pin));
  const entries =
    route === "clips/"
      ? sorted.filter(isClip)
      : sorted.slice((page - 1) * 10, page * 10);
  const profilePhoto = avatar(name, s.avatar && base + "avatar.jpg");
  const count = home ? posts.length : entries.length;
  let body;
  if (single) body = renderPost(single, base, profile, true);
  else if (route === "people/")
    body = `<section class="directory"><h2>People I recommend</h2>${people(picks)}</section>`;
  else if (route === "about/")
    body = `<section class="about"><h2>About</h2><div class="prose">${md.render(s.about)}</div><div class="links">${links}</div></section>`;
  else
    body = `<section class="entries">
    <div class="feed-tabs"><h2>${home ? (page > 1 ? "Earlier posts" : "All posts") : "Clips"}</h2>
    <span>${count} ${home ? "post" : "clip"}${count === 1 ? "" : "s"}</span>
    <a class="action" href="${base}feed.xml" title="RSS feed" aria-label="RSS feed">${icon("rss")}</a></div>
    ${entries.map((p) => renderPost(p, base, profile, false)).join("") || '<p class="empty">New posts will appear here.</p>'}
    ${
      home && posts.length > 10
        ? `<nav class="paging" aria-label="More posts">
      ${page > 1 ? `<a href="${base}${page === 2 ? "" : "page/" + (page - 1) + "/"}">${icon("back")} Newer</a>` : ""}
      ${page * 10 < posts.length ? `<a href="${base}page/${page + 1}/">Older ${icon("next")}</a>` : ""}
      </nav>`
        : ""
    }
    </section>`;
  return `<!doctype html><html lang="en" data-theme="${esc(s.theme)}"><head>
    <meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
    <title>${esc(route ? title + " · " + name : name)}</title>
    <meta name="description" content="${esc(single ? clean(single.body).slice(0, 160) : s.bio)}">
    <link rel="canonical" href="${esc(url + route)}"><link rel="alternate" type="application/rss+xml" href="${base}feed.xml">
    <link rel="preload" href="${base}inter.woff2" as="font" type="font/woff2" crossorigin>
    <link rel="stylesheet" href="${base}style.css${cacheKey}"><script src="${base}browser.js${cacheKey}" defer></script></head>
    <body><div class="workspace">
    <header class="rail">
      <a class="brand" href="${base}">${mark}<span>${esc(wordmark)}</span></a>
      <a class="follow" href="${base}feed.xml" data-follow>${icon("follow")}<span>Follow ${esc(first)}</span></a>
      <nav aria-label="Site">${nav.map(([r, label, i]) => `<a href="${base + r}" ${(home && !r) || r === route ? 'aria-current="page"' : ""}>${icon(i)}${label}</a>`).join("")}</nav>
      ${links ? `<section class="links"><h2>Elsewhere</h2>${links}</section>` : ""}
      <div class="rail-end">
        <a href="${base}profile.json">${icon("signed")}Signed profile</a>
        <a href="https://mdt.sh">${mark}Published with MDT</a>
      </div>
    </header>
    <div class="frame">
      <main>
        <div class="toolbar">
          ${single ? `<a href="${base}" class="back">${icon("back")} All posts</a>` : `${icon(glyph)} ${section}`}
          <div class="actions">
            ${copyButton("./", "Copy page link")}
            ${panel ? `<button class="action panel" hidden aria-label="Toggle recommendations" aria-expanded="true" aria-controls="recommendations" title="Toggle recommendations">${icon("panel")}</button>` : ""}
          </div>
        </div>
        ${
          single
            ? ""
            : `<section class="intro">
          ${profilePhoto}
          <div><h1><a href="${base}">${esc(name)}</a></h1>${s.bio ? `<p>${esc(s.bio)}</p>` : ""}</div>
        </section>`
        }
        ${live && route === "" ? `<div id="updates" data-stamp="${stamp}" aria-live="polite"></div>` : ""}
        ${body}
      </main>
      ${
        panel
          ? `<aside id="recommendations">
        <h2 class="toolbar">${icon("people")} People I recommend
        <a class="action" href="${base}people/" aria-label="All recommendations" title="All recommendations">${icon("next")}</a></h2>
        ${people(picks.slice(0, 5))}
        ${picks.length > 5 ? `<a class="more" href="${base}people/">All recommendations ${icon("next")}</a>` : ""}
      </aside>`
          : ""
      }
    </div>
    <footer><a href="${base}profile.json">Signed profile</a><a href="https://mdt.sh">Published with MDT</a></footer>
    </div><dialog aria-labelledby="follow-heading"><form method="dialog"><button class="action" aria-label="Close">${icon("close")}</button></form>
    <h2 id="follow-heading">Follow ${esc(first)}</h2>
    <a class="follow" href="${follow(author, name)}" data-handoff>${mark} Open in MDT ${icon("external")}</a>
    <div class="rss-row"><a href="${base}feed.xml">${icon("rss")} Read via RSS</a>
    <button class="copy" data-copy="${base}feed.xml">Copy RSS link</button></div>
    ${picks.length ? `<section hidden id="more"><h3>${esc(first)} also recommends</h3>${people(picks.slice(0, 3))}</section>` : ""}
    </dialog><div class="status" role="status"></div></body></html>`;
}
