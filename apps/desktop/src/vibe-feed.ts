import { z } from "zod";
import type { Entry } from "./Morning";
import type { Post } from "./types";

const place = z.object({
  view: z.enum([
    "feed",
    "discover",
    "profile",
    "library",
    "network",
    "transfers",
    "clips",
  ]),
  following: z.boolean(),
  explore: z.boolean().optional(),
  morning: z.boolean(),
  savedOnly: z.boolean(),
  tag: z.string(),
  person: z.string(),
  selected: z.string(),
  searching: z.boolean(),
  query: z.string(),
  y: z.number().nonnegative(),
  reader: z.boolean(),
});
export type Place = z.infer<typeof place>;
const location = z.object({
  origin: place,
  search: z.string().max(180).optional(),
  draft: z
    .object({
      base: z.object({
        revision: z.string(),
        plan: z.string(),
        previous: z.string().nullable(),
      }),
      plan: z.string(),
    })
    .optional(),
  label: z.string(),
  sample: z.array(z.string().max(256)).max(5).optional(),
  postId: z.string().max(256).optional(),
  scope: z.array(z.enum(["rules", "page", "post"])).optional(),
});
export type Location = z.infer<typeof location>;
export type Visit = { id: string; location: Location; working?: boolean };
export type Preview = [
  { current: Entry[]; proposed: Entry[]; evaluated: number },
  Post[],
];
export function restoreLocation(s?: string): Location | undefined {
  if (!s) return;
  try {
    return location.safeParse(JSON.parse(s)).data;
  } catch {
    return;
  }
}
export function searchInstruction() {
  return "For requests to find or filter posts in the loaded feed, start your answer with a fenced mdt-search block containing one plain text query line. Optional operators: has:image, has:audio, has:video, has:link, has:file, has:media, is:reply, is:like, is:quote, is:repost, from:oneword, via:platform. Remaining words form one literal phrase. Combine by spaces. Use * alone to clear. Do not claim counts. Otherwise omit the search block.";
}
export function queryFrom(answer: string) {
  const q = answer
    .match(/```mdt-search\s*\n([^\n`]{1,180})\n?```/i)?.[1]
    ?.trim();
  return q === "*" ? "" : q || undefined;
}
// Unambiguous filters can run locally while the assistant is still responding.
export function instantQuery(q: string) {
  const m = q
    .trim()
    .toLowerCase()
    .match(
      /^(?:please )?(?:find|show|filter|search)(?: me)?(?: only)? (?:all )?(?:the )?(?:posts? (?:that have |with |containing ))?(images?|photos?|pictures?|videos?|audio|links?|files?|media|replies|quotes?|reposts?)(?: posts?)?[.!?]?$/,
    );
  if (!m) return;
  const noun = m[1].replace(/s$/, "");
  if (noun === "replie") return "is:reply";
  if (noun === "repost" || noun === "quote") return "is:" + noun;
  return "has:" + (/photo|picture/.test(noun) ? "image" : noun);
}
export function visibleAnswer(answer: string) {
  return answer
    .replace(/```mdt-(?:search|feed|ui)\s*[\s\S]*?(?:```|$)/gi, "")
    .trim();
}
