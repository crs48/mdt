import { useRef, useState } from "react";
import type { FeedbackMetadata } from "./types";
import { Badge } from "./components/shadcn";
import type { Attribution } from "./vibe-client";
import "./ai-badge.css";

export function aiCredit(info?: Attribution): Attribution {
  if (!info || !["local", "claude", "codex"].includes(info.provider))
    return { provider: "unknown", reported: false };
  const { provider, model } = info;
  if (
    typeof model !== "string" ||
    !/^[a-z\d][a-z\d._:+/-]{0,159}$/i.test(model) ||
    /^(?:users|home|private|tmp|var)\//i.test(model) ||
    model.includes("..")
  )
    return { provider, reported: false };
  return { provider, model, reported: info.reported === true };
}
function label(info: Attribution) {
  const { provider, model, reported } = aiCredit(info);
  const name =
    provider === "local"
      ? "Local model"
      : provider === "claude"
        ? "Claude"
        : provider === "codex"
          ? "Codex"
          : "";
  if (!name) return "Model undisclosed";
  return (
    name +
    " · " +
    (model
      ? (reported ? "" : "requested model ") + model
      : "model ID unavailable")
  );
}
export function AiBadge({
  ai,
  feedback,
  web = false,
}: {
  ai?: Attribution[];
  feedback?: FeedbackMetadata;
  web?: boolean;
}) {
  const panel = useRef<HTMLSpanElement>(null);
  const [open, setOpen] = useState(false);
  const credits = Array.isArray(ai) ? ai.slice(0, 8) : [];
  if (!credits.length && !feedback) return null;
  const tip = credits.length
    ? "AI assisted · " + credits.map(label).join(", ")
    : "Feedback details";
  function toggle(trigger: HTMLElement) {
    const el = panel.current;
    if (!el) return;
    if (el.matches(":popover-open")) {
      el.hidePopover();
      return;
    }
    const box = trigger.getBoundingClientRect();
    el.showPopover();
    const top = box.bottom + 8;
    el.style.left =
      Math.max(10, Math.min(innerWidth - el.offsetWidth - 10, box.left - 12)) +
      "px";
    el.style.top =
      Math.max(
        10,
        top + el.offsetHeight < innerHeight - 10
          ? top
          : box.top - el.offsetHeight - 8,
      ) + "px";
  }
  return (
    <>
      <Badge
        className="ai-badge"
        tabIndex={0}
        role="button"
        aria-haspopup="dialog"
        aria-expanded={open}
        aria-label={tip + " · View metadata"}
        data-tip={open ? undefined : tip}
        data-tip-side="top"
        title={web ? tip : undefined}
        onKeyDown={(e) => {
          if (e.key === "Enter" || e.key === " ") {
            e.preventDefault();
            e.stopPropagation();
            toggle(e.currentTarget);
          }
        }}
        onClick={(e) => {
          e.stopPropagation();
          toggle(e.currentTarget);
        }}
      >
        {credits.length ? "AI" : "Details"}
      </Badge>
      <span
        ref={panel}
        popover="auto"
        role="dialog"
        aria-label="Post metadata"
        className="post-metadata"
        onToggle={(e) => setOpen(e.currentTarget.matches(":popover-open"))}
        onKeyDown={(e) => e.stopPropagation()}
        onClick={(e) => e.stopPropagation()}
      >
        <strong>Post metadata</strong>
        <button
          type="button"
          aria-label="Close metadata"
          onClick={() => panel.current?.hidePopover()}
        >
          ×
        </button>
        {credits.map((c, i) => (
          <span key={i}>
            <b>AI assistance</b>
            {label(c)}
            {c.chat_history && (
              <>
                <b>Shared chat history</b>
                <span className="metadata-text">{c.chat_history}</span>
              </>
            )}
          </span>
        ))}
        {feedback && (
          <span>
            <b>Feedback</b>MDT {feedback.version} · {feedback.area}
            {feedback.stack_trace && (
              <>
                <b>Stack trace</b>
                <span className="metadata-text">{feedback.stack_trace}</span>
              </>
            )}
          </span>
        )}
      </span>
    </>
  );
}
