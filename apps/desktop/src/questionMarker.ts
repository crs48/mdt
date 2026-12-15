import type { Post } from "./types";

// Display helpers only. Export, verify and revise against the original body.
const display = /^<!--mdt-display:.*?-->\n\n/;
const marker = /^<!--mdt-(question|answer|poll-report):(.*?)-->\n\n/;

export const interactionMarker = (body: string) =>
  marker.exec(body.replace(display, ""));
export const stripInteraction = (body: string) => body.replace(marker, "");
export const questionContent = (p: Post) =>
  stripInteraction(p.body.replace(display, ""));

export function questionLink(post: Post) {
  if (post.metadata.source) return null;
  const kind = interactionMarker(post.body)?.[1];
  return kind === "question" ? post.id : kind ? post.metadata.reply_to : null;
}

// Strip only an exact trailing list that the ballot will render interactively.
export function promptProse(post: Post, options: { label: string }[]) {
  const body = questionContent(post);
  const suffix = "\n\n" + options.map((o) => "- " + o.label).join("\n");
  return options.length && body.endsWith(suffix)
    ? body.slice(0, -suffix.length)
    : body;
}
