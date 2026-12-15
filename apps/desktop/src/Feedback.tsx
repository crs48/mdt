import type { Attribution } from "./vibe-client";
import { invoke } from "@tauri-apps/api/core";
import type { FeedbackMetadata } from "./types";
import { version } from "../../../package.json";

export const feedbackTag = "mdt.sh/o/feedback";

export function feedbackRequest(text: string) {
  return /^(?:\/feedback\b|(?:please |(?:can|could) you |i(?:['’]d like| want) to )?(?:help me )?(?:file (?:a |an )?(?:bug|issue)|report (?:a |an |this )?(?:bug|issue|problem)|(?:send|give|share|submit|provide|leave) (?:some |mdt )?feedback)\b)/i.test(
    text.trim(),
  );
}

// Best effort only. Both destinations require a separate, visible review.
export function scrub(text: string, names: string[]) {
  let result = text
    .normalize("NFKC")
    .replace(/[\p{Cf}\u0000-\u0008\u000b-\u001f]/gu, "")
    .replace(
      /-----BEGIN .*?PRIVATE KEY-----[\s\S]*?(?:-----END .*?PRIVATE KEY-----|$)/gi,
      "[key]",
    )
    .replace(
      /\b(?:bearer|password|passcode|(?:client[ _-]?)?secret|(?:(?:access|refresh|id)[ _-]?)?token|api[ _-]?key|(?:proxy-)?authorization|(?:set-)?cookie|session[ _-]?id|recovery[ _-]?(?:phrase|code)|seed[ _-]?phrase)["']?[ \t]*[:= ].*$/gim,
      "[credential]",
    )
    .replace(
      /(?:https?:\/\/|file:\/\/|mdt:|www\.)\S+|[^\s@]+@[^\s@]+|[@#][\p{L}\p{N}_.:/-]+/giu,
      "[contact]",
    )
    .replace(
      /(?:[a-z]:\\|~?\/(?:Users|home|private|var|tmp|etc)\/).*$/gim,
      "[path]",
    )
    .replace(
      /\b(?:[\p{L}\d-]+\.)+[\p{L}]{2,}(?:\/\S*)?|\b(?:\d{1,3}\.){3}\d{1,3}\b/giu,
      "[address]",
    )
    .replace(/(?:\+?\d[ \t().-]*){6,}\d|[\w-]{24,}/g, "[identifier]")
    .replace(
      /\b(?:my name is|i live at|my address is)\s+.*$/gim,
      "[personal detail]",
    );
  const known = new Set(
    names
      .flatMap((n) => n.normalize("NFKC").split(/[^\p{L}\p{M}\p{N}_]+/u))
      .filter((n) => n.length > 1)
      .map((n) => n.toLowerCase()),
  );
  result = result.replace(/[\p{L}\p{M}\p{N}_]+/gu, (word) =>
    known.has(word.toLowerCase()) ? "[name]" : word,
  );
  return result.trim();
}

export type FeedbackContext = {
  names: string[];
  author: string;
  area: string;
  openChannel: (tag: string) => void;
  refresh: () => void;
};
export type Report = {
  area: string;
  text: string;
  phase: "start" | "notes" | "draft" | "review" | "confirmed" | "done" | "edit";
  ai?: Attribution[];
  trace?: string;
  addingTrace?: boolean;
  request?: {
    feedback: FeedbackMetadata;
    body: string;
    key: string;
    ai?: Attribution[];
  };
};
export function feedbackPrompts(r: Report, model: string, enabled: boolean) {
  if (r.addingTrace) return ["Cancel stack trace"];
  const trace = r.trace ? "Remove stack trace" : "Add stack trace";
  switch (r.phase) {
    case "start":
      return ["Report a bug", "Suggest a feature"];
    case "done":
      return ["Show feedback", "Back to chat"];
    case "edit":
      return ["Keep my wording"];
    case "review":
      return ["I checked for private details", "Edit feedback", trace];
    case "confirmed":
      return ["Publish publicly", "Edit feedback"];
    case "notes":
      return [
        ...(enabled && r.text.length <= 6000 ? ["Send to " + model] : []),
        "Review post",
        "Edit feedback",
        trace,
      ];
    case "draft":
      return [
        "Review post",
        "Edit feedback",
        trace,
        ...(enabled ? ["Make it shorter"] : []),
      ];
  }
}
export function publicBody(r: Report) {
  return "#" + feedbackTag + "\n\n" + r.text;
}
export function feedbackMetadata(r: Report): FeedbackMetadata {
  return {
    version,
    area: r.area,
    ...(r.trace ? { stack_trace: r.trace } : {}),
  };
}
export async function publishFeedback(request: NonNullable<Report["request"]>) {
  await invoke("publish", {
    body: request.body,
    feedback: request.feedback,
    ...(request.ai?.length ? { ai: request.ai } : {}),
    replyTo: null,
    circleId: null,
    attachments: [],
    destinations: [],
    idempotencyKey: request.key,
  });
}
