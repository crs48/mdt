import { invoke } from "@tauri-apps/api/core";
import { version } from "../../../package.json";

const feedbackTag = "mdt.sh/o/feedback";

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
      /\b(?:bearer|password|passcode|secret|token|api[ _-]?key|authorization)\s*[:= ]\s*.*$/gim,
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

export type Report = {
  area: string;
  turns: { role: "user" | "assistant"; content: string }[];
  text: string;
  phase: "notes" | "draft" | "review" | "done";
  editing?: boolean;
  busy?: "draft" | "publish";
  error?: string;
  confirmed?: boolean;
  request?: { body: string; key: string };
};

export function addNote(area: string, note: string, prev?: Report): Report {
  const text = prev?.editing
    ? note
    : [prev?.text, note].filter(Boolean).join("\n\n");
  const turns = prev?.turns ?? [];
  return {
    area: prev?.area ?? area,
    phase: "notes",
    text,
    request: prev?.request,
    turns: note ? [...turns, { role: "user", content: note }] : turns,
  };
}

export type FeedbackContext = {
  names: string[];
  author: string;
  area: string;
  openChannel: (tag: string) => void;
  refresh: () => void;
};

export default function Feedback({
  report: r,
  update,
  edit,
  suggest,
  names,
  author,
  provider,
  enabled,
  openChannel,
  refresh,
  pending,
}: FeedbackContext & {
  report: Report;
  update: (changes: Partial<Report>) => void;
  edit: () => void;
  suggest: (text: string) => void;
  provider: string;
  enabled: boolean;
  pending: boolean;
}) {
  const body =
    "#" + feedbackTag + "\n\n" + r.text + "\n\nMDT " + version + " · " + r.area;
  const model =
    provider === "local"
      ? "your local model"
      : provider === "codex"
        ? "Codex"
        : "Claude";
  async function draft() {
    update({ busy: "draft", error: "" });
    try {
      const answer = await invoke<string>("vibe_feedback", {
        id: crypto.randomUUID(),
        provider,
        notes: r.text,
      });
      if (answer.length > 12000) throw Error();
      const text = scrub(answer, names);
      if (!text || text.length > 6000) throw Error();
      update({
        busy: undefined,
        phase: "draft",
        text,
        turns: [...r.turns, { role: "assistant", content: text }],
      });
    } catch {
      update({
        busy: undefined,
        error: "Couldn’t draft with AI. Try again or review your own wording.",
      });
    }
  }
  async function publish() {
    const request =
      r.request?.body === body ? r.request : { body, key: crypto.randomUUID() };
    update({ busy: "publish", request, error: "" });
    try {
      await invoke("publish", {
        body,
        replyTo: null,
        circleId: null,
        attachments: [],
        destinations: [],
        idempotencyKey: request.key,
      });
      update({ phase: "done", busy: undefined });
      refresh();
    } catch {
      update({
        busy: undefined,
        error:
          "Couldn’t confirm publication. Retry with the same text to avoid duplicates.",
      });
    }
  }
  const locked = !!r.busy || pending;
  return (
    <div className="vd-feedback">
      {!r.turns.length && (
        <article>
          What could work better? Describe what happened or share an idea. I’ll
          keep this separate from your other messages and attachments.
        </article>
      )}
      {r.turns.map((turn, i) => (
        <article data-speaker={turn.role} key={i}>
          {turn.content}
        </article>
      ))}
      {!r.text ? (
        <div className="vd-suggestions">
          <button disabled={pending} onClick={() => suggest("When I ")}>
            Report a bug
          </button>
          <button
            disabled={pending}
            onClick={() => suggest("I’d love to be able to ")}
          >
            Suggest a feature
          </button>
        </div>
      ) : r.phase === "done" ? (
        <article role="status">
          Posted to MDT. Saved locally and ready to share.
          <button onClick={() => openChannel(feedbackTag)}>
            #{feedbackTag} ↗
          </button>
        </article>
      ) : r.editing ? (
        <p>Edit the text below and press Send to check it again.</p>
      ) : r.phase === "review" ? (
        <article>
          <p>
            Here’s the public post, signed as <strong>{author}</strong>. Copies
            may persist.
          </p>
          <pre>{body}</pre>
          <label>
            <input
              type="checkbox"
              disabled={locked}
              checked={!!r.confirmed}
              onChange={(e) => update({ confirmed: e.target.checked })}
            />{" "}
            I checked for private details
          </label>
          <div className="vd-suggestions">
            <button disabled={locked} onClick={edit}>
              Edit
            </button>
            <button
              className="vd-primary"
              disabled={locked || !r.confirmed}
              onClick={publish}
            >
              {r.busy ? "Posting…" : "Publish publicly"}
            </button>
          </div>
        </article>
      ) : (
        <article>
          {r.phase === "notes" ? (
            <>
              {r.turns.length > 1 && (
                <>
                  <p>Here’s the updated text after redaction.</p>
                  <pre>{r.text}</pre>
                </>
              )}
              <p>
                Check for personal details.{" "}
                {enabled
                  ? "Only the latest redacted text goes to " +
                    model +
                    " if you choose to send it."
                  : "You can post this in your own words."}
              </p>
            </>
          ) : (
            <p>
              How does that sound? Add details below or review the public post.
            </p>
          )}
          <div className="vd-suggestions">
            {r.phase === "notes" && r.turns.length === 1 && (
              <button disabled={locked} onClick={() => suggest("I expected ")}>
                Add expected result
              </button>
            )}
            {enabled && r.phase === "notes" && (
              <button disabled={locked || r.text.length > 6000} onClick={draft}>
                {r.busy ? "Drafting…" : "Send to " + model}
              </button>
            )}
            <button disabled={locked} onClick={edit}>
              Edit
            </button>
            <button
              disabled={locked}
              onClick={() =>
                update({ phase: "review", confirmed: false, error: "" })
              }
            >
              Review post
            </button>
          </div>
          {r.text.length > 6000 && (
            <p>Shorten the notes to 6,000 characters for AI drafting.</p>
          )}
        </article>
      )}
      {r.error && <p role="alert">{r.error}</p>}
    </div>
  );
}
