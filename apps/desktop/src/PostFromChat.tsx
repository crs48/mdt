import type { Message, Attribution } from "./vibe-client";

import { scrub } from "./Feedback";

export type Writing = {
  target: string | null;
  current: string;
  blocked: boolean;
  insert: (text: string) => void;
};

function creditFor(info?: Attribution) {
  if (!info) return "AI assistance via Vibe (model unknown)";
  const provider =
    info.provider === "local"
      ? "Local model"
      : info.provider === "claude"
        ? "Claude"
        : "Codex";
  const id = info.model?.trim();
  if (
    !id ||
    !/^[a-z\d][a-z\d._:+/-]{0,159}$/i.test(id) ||
    /^(?:users|home|private|tmp|var)\//i.test(id)
  )
    return provider + " via Vibe (model ID unavailable)";
  return (
    provider + " via Vibe · " + (info.reported ? "" : "requested model ") + id
  );
}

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
    p.credit ? "Remove credit" : "Credit the model",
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
    p.credit ? "Assisted by " + creditFor(answer.attribution) : "",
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
  return { draft, history, result };
}
