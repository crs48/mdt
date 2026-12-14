import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { version } from "../../../package.json";
import { Button } from "./components/ui";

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

type Props = {
  initial: string;
  names: string[];
  author: string;
  area: string;
  provider: string;
  enabled: boolean;
  openChannel: (tag: string) => void;
  refresh: () => void;
};

export default function Feedback({
  initial,
  names,
  author,
  area,
  provider,
  enabled,
  openChannel,
  refresh,
}: Props) {
  const [text, edit] = useState(initial.replace(/^\/feedback\s*/i, ""));
  const [phase, step] = useState<
    "notes" | "model" | "draft" | "review" | "done"
  >("notes");
  const [confirmed, confirm] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, fail] = useState("");
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => {
    if (phase === "review" || phase === "model") heading.current?.focus();
  }, [phase]);
  const job = useRef("");
  const request = useRef({ body: "", key: "" });
  useEffect(
    () => () => {
      if (job.current)
        void invoke("vibe_cancel", { id: job.current }).catch(() => {});
    },
    [],
  );
  const clean = scrub(text, names);
  const [surface] = useState(area);
  const body =
    "#" + feedbackTag + "\n\n" + clean + "\n\nMDT " + version + " · " + surface;
  function review(next: "model" | "review") {
    confirm(false);
    edit(clean);
    fail("");
    step(next);
  }
  async function draft() {
    const id = crypto.randomUUID();
    job.current = id;
    setBusy(true);
    fail("");
    try {
      const answer = await invoke<string>("vibe_feedback", {
        id,
        provider,
        notes: clean,
      });
      if (answer.length > 12000) throw Error();
      const result = scrub(answer, names);
      if (!result || result.length > 6000) throw Error();
      edit(result);
      step("draft");
    } catch {
      fail("Couldn’t draft with AI. Try again or review your own wording.");
    } finally {
      job.current = "";
      setBusy(false);
    }
  }
  async function publish() {
    setBusy(true);
    fail("");
    if (request.current.body !== body)
      request.current = { body, key: crypto.randomUUID() };
    try {
      await invoke("publish", {
        body,
        replyTo: null,
        circleId: null,
        attachments: [],
        destinations: [],
        idempotencyKey: request.current.key,
      });
      step("done");
      refresh();
    } catch {
      fail(
        "Couldn’t confirm publication. Retry with the same text to avoid duplicates.",
      );
    } finally {
      setBusy(false);
    }
  }
  const preview = phase === "model" || phase === "review";
  const model =
    provider === "local"
      ? "your local model"
      : provider === "codex"
        ? "Codex"
        : "Claude";
  return (
    <div className="vd-scroll vd-feedback" key={phase}>
      <button
        className="vd-channel"
        disabled={busy}
        onClick={() => openChannel(feedbackTag)}
      >
        #{feedbackTag} ↗
      </button>
      {phase === "done" ? (
        <p role="status">
          Posted to MDT. Your feedback is saved locally and ready to share.
        </p>
      ) : (
        <>
          <h2 tabIndex={-1} ref={heading}>
            {phase === "review"
              ? "Review public post"
              : phase === "model"
                ? "Check what goes to " + model
                : phase === "draft"
                  ? "Edit your draft"
                  : "What could work better?"}
          </h2>
          {preview ? (
            <pre>{phase === "model" ? clean : body}</pre>
          ) : (
            <>
              <p>
                For a bug, describe the steps, what you expected and what
                happened. For an idea, tell us what you’d like to do and why.
              </p>
              <textarea
                autoFocus
                aria-label="Feedback"
                maxLength={6000}
                value={text}
                onChange={(e) => edit(e.target.value)}
                placeholder="When I…"
              />
            </>
          )}
          {phase === "review" ? (
            <label>
              <input
                type="checkbox"
                aria-label="I checked for private details"
                checked={confirmed}
                disabled={busy}
                onChange={(e) => confirm(e.target.checked)}
              />{" "}
              I checked for private details. This post is public and signed as{" "}
              <strong>{author}</strong>. Copies may persist.
            </label>
          ) : (
            <p>
              Only your feedback is used. Chat history, posts and files stay
              out. Automatic redaction can miss details. Remove anything
              personal.
            </p>
          )}
          <div>
            {preview ? (
              <>
                <Button
                  disabled={busy}
                  onClick={() => {
                    fail("");
                    step("draft");
                  }}
                >
                  Edit
                </Button>
                {phase === "model" ? (
                  <Button disabled={busy || !clean} onClick={draft}>
                    {busy ? "Drafting…" : "Send to " + model}
                  </Button>
                ) : (
                  <Button
                    disabled={busy || !clean || !confirmed}
                    onClick={publish}
                  >
                    {busy ? "Posting…" : "Publish publicly"}
                  </Button>
                )}
              </>
            ) : (
              <>
                {enabled && (
                  <Button disabled={!clean} onClick={() => review("model")}>
                    Draft with AI
                  </Button>
                )}
                <Button disabled={!clean} onClick={() => review("review")}>
                  Review post
                </Button>
              </>
            )}
          </div>
          {error && <p role="alert">{error}</p>}
        </>
      )}
    </div>
  );
}
