import { aiCredit } from "./AiBadge";
import type { Message, Attribution } from "./vibe-client";

import { scrub } from "./Feedback";

export type Writing = {
  target: string | null;
  current: string;
  blocked: boolean;
  ai?: Attribution[];
  insert: (text: string, ai: Attribution[]) => void;
};

export type Transfer = {
  index: number;
  target: string | null;
  preview?: string;
  credit?: boolean;
  share?: boolean;
  replace?: boolean;
  editing?: "draft" | "history";
  draft?: string;
  history?: string;
};
export function postPrompts(p: Transfer, writing: Writing) {
  if (p.editing) return ["Keep my wording"];
  return [
    "Continue in editor",
    p.credit === false ? "Credit the model" : "Hide model",
    ...(p.index > 0
      ? [p.share ? "Remove chat history" : "Include chat history"]
      : []),
    ...(writing.current
      ? [p.replace ? "Append to draft" : "Replace current draft"]
      : []),
    "Edit wording",
    ...(p.share ? ["Edit chat history"] : []),
    "Keep chatting",
  ];
}
export function postText(
  p: Transfer,
  messages: Message[],
  names: string[],
  writing: Writing,
) {
  const answer = messages[p.index];
  const draft = p.draft ?? answer.content;
  const history =
    p.history ??
    messages
      .slice(Math.max(0, p.index - 30), p.index)
      .map(
        (m) =>
          (m.role === "user" ? "Me" : "Vibe") + ": " + scrub(m.content, names),
      )
      .join("\n\n");
  const result = [
    p.replace ? "" : writing.current,
    draft.trim(),

    p.share
      ? "Conversation excerpt\n\n" +
        scrub(history, names)
          .split("\n")
          .map((line) => "> " + line)
          .join("\n")
      : "",
  ]
    .filter(Boolean)
    .join("\n\n");
  const credit = aiCredit(p.credit === false ? undefined : answer.attribution);
  const previous = p.replace ? [] : (writing.ai ?? []);
  const ai = [
    ...previous.filter(
      (c) =>
        c.provider !== credit.provider ||
        c.model !== credit.model ||
        c.reported !== credit.reported,
    ),
    credit,
  ].slice(-8);
  return { draft, history, result, ai };
}
