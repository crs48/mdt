import { strip } from "./display";
import type { Post } from "./types";
export function relation(post: Post) {
  const { metadata: m, body } = post;
  if (m.source || m.reply_to) return;
  const quote = /^\[Quote\]\(mdt:\/\/post\/([a-f0-9]{64})\)\n\n/.exec(body);
  if (quote)
    return {
      kind: "quote",
      id: quote[1],
      text: body.slice(quote[0].length),
    } as const;
  if (m.revision || m.attachments.length) return;
  const bookmark = /^\[Bookmark\]\(mdt:\/\/post\/([a-f0-9]{64})\)$/.exec(body);
  if (bookmark) return { kind: "bookmark", id: bookmark[1], text: "" } as const;
  const repost = /^\[Repost\]\(mdt:\/\/post\/([a-f0-9]{64})\)$/.exec(body);
  if (repost) return { kind: "repost", id: repost[1], text: "" } as const;
  const like =
    /^\[Like\]\(mdt:\/\/post\/([a-f0-9]{64})\/([a-f0-9]{64})\/([a-f0-9]{64})\)$/.exec(
      body,
    );
  if (like)
    return {
      kind: "like",
      id: like[1],
      author: like[2],
      root: like[3],
      text: "",
    } as const;
}
export const quoteBody = (id: string, text: string) =>
  "[Quote](mdt://post/" + id + ")\n\n" + text;
export const plain = (post: Post) =>
  strip(relation(post)?.text ?? post.body)
    .replace(/!?\[[^\]]*\]\(media\/[a-f0-9]+\)/g, "")
    .replace(/^#+ |\*\*/g, "")
    .trim() ||
  post.metadata.attachments[0]?.name ||
  "View post";
