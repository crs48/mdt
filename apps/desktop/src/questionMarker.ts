import type { Post } from "./types";

// Display helpers only. Export, verify and revise against the original body.
const display = /^<!--mdt-display:.*?-->\n\n/;
export const questionContent = (p: Post) => p.body.replace(display, "");

export function questionLink(post: Post) {
  if (post.metadata.source) return null;
  const kind = post.metadata.interaction?.kind;
  return kind === "question" ? post.id : kind ? post.metadata.reply_to : null;
}

// An editor may add a final newline. Keep unrelated lists and prose intact.
export function stripChoiceList(body: string, options: { label: string }[]) {
  if (!options.length) return body;
  const text = body.replace(/\r?\n$/, "");
  const newline = text.includes("\r\n") ? "\r\n" : "\n";
  const list = options.map((o) => "- " + o.label).join(newline);
  if (text === list) return "";
  const suffix = newline + newline + list;
  return text.endsWith(suffix) ? text.slice(0, -suffix.length) : body;
}

// Only remove a literal copy of the signed question. A hand-written file
// may start right away with a paragraph that belongs in the context.
export function stripPromptHeading(body: string, prompt: string) {
  const [first] = body.split(/\r?\n/, 1);
  if (first !== "# " + prompt && first !== prompt) return body;
  return body.slice(first.length).replace(/^(?:\r?\n){1,2}/, "");
}

export function promptProse(post: Post, options: { label: string }[]) {
  return stripChoiceList(questionContent(post), options);
}
