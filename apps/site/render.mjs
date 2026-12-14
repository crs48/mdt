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

function people(items, compact = false) {
  return items
    .map((r, i) => {
      const initials = r.name
        .trim()
        .split(/\s+/)
        .slice(0, 2)
        .map((n) => Array.from(n)[0])
        .join("");
      return `<article class="person">
      <span class="initials tone-${i % 4}" aria-hidden="true">${esc(initials)}</span>
      <div><h3>${r.url ? `<a href="${web(r.url)}">${esc(r.name)} <span class="arrow">↗</span></a>` : esc(r.name)}</h3>
      <p>${esc(r.note)}</p>
      <div class="person-actions">
      ${r.start ? `<a href="${web(r.start)}">Start here ↗</a>` : ""}
      ${r.author && !compact ? `<a href="${follow(r.author, r.name)}">Follow in MDT</a>` : ""}</div>
      </div></article>`;
    })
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

function renderPost(post, base, pin, single) {
  const stamp = date(post);
  const body = clean(post.body);
  const preview = !single && body.length > 680;
  const href = base + path(post);
  const text = preview
    ? body.slice(0, 640).replace(/\s+\S*$/u, "") + "…"
    : body;
  const heading = /^# ([^\n]+)(?:\n|$)/.exec(text);
  return `<article class="note">
    <div class="meta">${pin === root(post) && !single ? '<span class="pinned">Pinned</span>' : ""}
    <a href="${href}"><time datetime="${stamp.toISOString()}">${stamp.toLocaleDateString("en-US", { month: "short", day: "numeric", year: "numeric", timeZone: "UTC" })}</time></a>
    <button class="copy" data-copy="${href}" aria-label="Copy link to post" title="Copy link">Copy link</button></div>
    ${heading ? `<h2><a href="${href}">${esc(heading[1])}</a></h2>` : ""}
    <div class="prose">${md.render(text.slice(heading?.[0].length ?? 0))}</div>
    ${(single ? post.metadata.attachments : post.metadata.attachments.slice(0, 1)).map((item) => renderMedia(item, base)).join("")}
    ${
      single
        ? '<a class="quiet" href="post.json" download>Download signed post ↓</a>'
        : `<a class="read" href="${href}">${preview ? "Keep reading" : post.metadata.attachments.length > 1 ? "See all files" : "Open post"} →</a>`
    }
    </article>`;
}

export function routes(profile, posts) {
  const s = profile.settings;
  const result = ["", "feed.xml", "profile.json", "style.css", "browser.js"];
  if (s.avatar) result.push("avatar.jpg");
  if (s.recommendations.length) result.push("people/");
  if (s.about || s.links.length) result.push("about/");
  if (posts.some(isClip)) result.push("clips/");
  for (const post of posts) result.push(path(post), path(post) + "post.json");
  for (let i = 1; i * 10 < posts.length; i++)
    result.push("page/" + (i + 1) + "/");
  return result;
}

export function render(profile, posts, route, live = false) {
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
    ["", "Notes"],
    ...(posts.some(isClip) ? [["clips/", "Clips"]] : []),
    ...(picks.length ? [["people/", "People"]] : []),
    ...(s.about || s.links.length ? [["about/", "About"]] : []),
  ];
  const title = single
    ? label(single)
    : nav.find(([r]) => route === r)?.[1] || "Notes";
  const links = s.links
    .map(
      (l) =>
        `<a href="${web(l.url)}">${esc(l.label)} <span class="arrow">↗</span></a>`,
    )
    .join("");
  const aside = `<aside>${
    picks.length
      ? `<section><h2>People I recommend</h2>${people(picks.slice(0, 3), true)}
    <a class="read" href="${base}people/">All recommendations →</a></section>`
      : ""
  }
    ${links ? `<section><h2>Elsewhere</h2><div class="links">${links}</div></section>` : ""}</aside>`;
  const stamp = posts.map((p) => p.id).join(".");
  const sorted = posts
    .slice()
    .sort((a, b) => Number(root(b) === s.pin) - Number(root(a) === s.pin));
  const entries =
    route === "clips/"
      ? sorted.filter(isClip)
      : sorted.slice((page - 1) * 10, page * 10);
  let body;
  if (single)
    body = `<main class="single"><a class="back" href="${base}">← All notes</a>${renderPost(single, base, s.pin, true)}</main>`;
  else if (route === "people/")
    body = `<main class="narrow"><h2>People I recommend</h2>${people(picks)}</main>`;
  else if (route === "about/")
    body = `<main class="narrow"><h2>About</h2><div class="prose">${md.render(s.about)}</div><div class="links">${links}</div></main>`;
  else
    body = `<main class="columns ${picks.length || links ? "" : "solo"}"><div class="entries">
    <div class="section-title"><h2>${home ? (page > 1 ? "Earlier notes" : "Latest notes") : "Clips"}</h2>
    <a class="rss" href="${base}feed.xml">RSS ↗</a></div>
    ${entries.map((post) => renderPost(post, base, s.pin, false)).join("") || '<p class="empty">New notes will appear here.</p>'}
    ${
      home
        ? `<nav class="paging">${page > 1 ? `<a href="${base}${page === 2 ? "" : "page/" + (page - 1) + "/"}">← Newer</a>` : ""}
    ${page * 10 < posts.length ? `<a href="${base}page/${page + 1}/">Older →</a>` : ""}</nav>`
        : ""
    }
    </div>${picks.length || links ? aside : ""}</main>`;
  return `<!doctype html><html lang="en" data-theme="${esc(s.theme)}"><head>
    <meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
    <title>${esc(route ? title + " · " + name : name)}</title>
    <meta name="description" content="${esc(single ? clean(single.body).slice(0, 160) : s.bio)}">
    <link rel="canonical" href="${esc(url + route)}"><link rel="alternate" type="application/rss+xml" href="${base}feed.xml">
    <link rel="stylesheet" href="${base}style.css"><script src="${base}browser.js" defer></script></head>
    <body><div class="wrap">
    <header><a class="brand" href="${base}"><span aria-hidden="true">✳</span> ${esc(wordmark)}</a>
    <nav aria-label="Site">${nav.map(([r, label]) => `<a href="${base + r}" ${(home && !r) || r === route ? 'aria-current="page"' : ""}>${label}</a>`).join("")}</nav></header>
    <section class="intro ${single ? "small" : ""}">
    ${s.avatar ? `<img class="portrait" src="${base}avatar.jpg" alt="">` : ""}
    <div class="identity"><h1><a href="${base}">${esc(name)}</a></h1>${!single && s.bio ? `<p>${esc(s.bio)}</p>` : ""}</div>
    <a class="follow" href="${base}feed.xml" data-follow><span>+</span> Follow ${esc(first)}</a></section>
    ${live && route === "" ? `<div id="updates" data-stamp="${stamp}" aria-live="polite"></div>` : ""}
    ${body}
    <footer><a href="${base}profile.json">Signed profile ↗</a><a href="https://mdt.sh">Published with MDT ↗</a></footer>
    </div><dialog aria-labelledby="follow-heading"><form method="dialog"><button aria-label="Close">×</button></form>
    <h2 id="follow-heading">Follow ${esc(first)}</h2>
    <a class="follow" href="${follow(author, name)}" data-handoff>Open in MDT ↗</a>
    <a class="rss" href="${base}feed.xml">Read via RSS ↗</a>
    <button class="copy" data-copy="${base}feed.xml">Copy RSS link</button>
    ${picks.length ? `<section hidden id="more"><h3>${esc(first)} also recommends</h3>${people(picks.slice(0, 3))}</section>` : ""}
    </dialog></body></html>`;
}
