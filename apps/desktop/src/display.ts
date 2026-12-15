import type { Attribution } from "./vibe-client";
import { readAudience } from "./audience";
import { unified } from "unified";
import remarkParse from "remark-parse";
import remarkGfm from "remark-gfm";
import remarkMath from "remark-math";

export type Card = {
  url: string;
  title?: string;
  description?: string;
  site?: string;
  icon?: string;
  image?: string;
};
export type Format = { name: string; style: string };
export type Choices = { ai?: Attribution[]; layout?: Format; links?: string[] };
export type Credits = { authors: string[]; lines: number[][] };
function readCredits(c: Credits | undefined) {
  if (
    c &&
    Array.isArray(c.authors) &&
    c.authors.length &&
    c.authors.every((n) => typeof n === "string" && n.length <= 80) &&
    Array.isArray(c.lines) &&
    c.lines.every(
      (l) =>
        Array.isArray(l) &&
        l.every((i) => Number.isInteger(i) && i >= 0 && i < c.authors.length),
    )
  )
    return c;
}
export type Display = { credits?: Credits; layout?: Format; cards?: Card[] };
export const styles = ["default", "article", "poem", "poster"];
export const validName = /^[a-z0-9][a-z0-9.-]{0,62}\/[a-z0-9][a-z0-9-]{0,39}$/;
const marker =
  /^(\[Quote\]\(mdt:\/\/post\/[a-f0-9]{64}\)\n\n)?<!--mdt-display:(.*?)-->\n\n/;
export function strip(body: string) {
  return (readAudience(body)?.body ?? body).replace(marker, "$1");
}
const encoded = (v: unknown) =>
  JSON.stringify(v).replace(
    /[<>-]/g,
    (c) => "\\u" + c.charCodeAt(0).toString(16).padStart(4, "0"),
  );
export function decorate(body: string, display: Display) {
  const { credits, layout, cards } = display;
  if (!credits && !layout && !cards?.length) return body;
  const prefix =
    /^\[Quote\]\(mdt:\/\/post\/[a-f0-9]{64}\)\n\n/.exec(body)?.[0] ?? "";
  const pack = (value: Display) =>
    prefix +
    "<!--mdt-display:" +
    encoded({ credits, ...value }) +
    "-->\n\n" +
    body.slice(prefix.length);
  const fits = (s: string) => new TextEncoder().encode(s).length < 253952;
  for (const candidate of [
    display,
    {
      layout,
      cards: cards?.map(({ url, title, description, site }) => ({
        url,
        title,
        description,
        site,
      })),
    },
    { layout, cards: cards?.map(({ url }) => ({ url })) },
  ]) {
    const result = pack(candidate);
    if (fits(result)) return result;
  }
  if (credits) throw Error("Shorten the shared post to fit all line credits.");
  return body;
}
export function readDisplay(raw: string): Display {
  const m = marker.exec(readAudience(raw)?.body ?? raw);
  if (!m) return {};
  try {
    const { credits, cards, layout } = JSON.parse(m[2]);
    const clean = (s: unknown, max: number) =>
      typeof s === "string" ? s.slice(0, max) : undefined;
    const image = (s: unknown) =>
      typeof s === "string" &&
      s.length < 56000 &&
      /^data:image\/jpeg;base64,[a-zA-Z0-9+/]+=*$/.test(s)
        ? s
        : undefined;
    return {
      credits: readCredits(credits),
      layout:
        typeof layout?.name === "string" &&
        validName.test(layout.name) &&
        styles.includes(layout.style)
          ? { name: layout.name, style: layout.style }
          : undefined,
      cards: Array.isArray(cards)
        ? cards
            .slice(0, 12)
            .filter((c) => webUrl(c?.url))
            .map((c) => ({
              url: c.url,
              title: clean(c.title, 180),
              description: clean(c.description, 320),
              site: clean(c.site, 80),
              icon: image(c.icon),
              image: image(c.image),
            }))
        : [],
    };
  } catch {
    return {};
  }
}
export function webUrl(value: unknown) {
  if (
    typeof value !== "string" ||
    value.length > 4096 ||
    !/^https?:\/\//i.test(value)
  )
    return;
  try {
    const url = new URL(value);
    if (!url.username && !url.password) return url;
  } catch {
    return;
  }
}
const parser = unified().use(remarkParse).use(remarkGfm).use(remarkMath);
type Node = {
  type: string;
  children?: Node[];
  url?: string;
  position?: { start: { offset?: number } };
  identifier?: string;
};
export function references(text: string) {
  if (!/(?:media\/|https?:|www\.)/i.test(text)) return [];
  const nodes: Node[] = [];
  const visit = (n: Node) => {
    nodes.push(n);
    n.children?.forEach(visit);
  };
  visit(parser.parse(text));
  const defs = new Map<string, string>();
  for (const n of nodes)
    if (
      n.type === "definition" &&
      n.identifier &&
      n.url &&
      !defs.has(n.identifier)
    )
      defs.set(n.identifier, n.url);
  return nodes.flatMap((n) => {
    if (!["image", "link", "linkReference", "imageReference"].includes(n.type))
      return [];
    const url = n.url ?? defs.get(n.identifier ?? "");
    if (
      !url ||
      (!url.startsWith("media/") &&
        (n.type.startsWith("image") || !webUrl(url)))
    )
      return [];
    return [{ url, offset: n.position!.start.offset! }];
  });
}
export const urls = (text: string) => [
  ...new Set(
    references(text)
      .map((r) => r.url)
      .filter((u) => webUrl(u)),
  ),
];
export function chosen(text: string, options: Choices, list = urls(text)) {
  return options.links === undefined
    ? list.slice(0, 1)
    : list.filter((u) => options.links?.includes(u)).slice(0, 12);
}
export function visuals(
  body: string,
  files: { hash: string }[],
  cards: Card[] = [],
) {
  const byUrl = new Map(cards.map((c) => [c.url, c]));
  const hashes = new Set(files.map((f) => "media/" + f.hash));
  return references(body).flatMap(({ url, offset }) => {
    const card = byUrl.get(url);
    byUrl.delete(url);
    return card || hashes.has(url) ? [{ url, offset, card }] : [];
  });
}
