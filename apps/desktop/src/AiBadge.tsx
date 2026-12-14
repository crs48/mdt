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
  web = false,
}: {
  ai?: Attribution[];
  web?: boolean;
}) {
  if (!Array.isArray(ai) || !ai.length) return null;
  const tip = "AI assisted · " + ai.slice(0, 8).map(label).join(", ");
  return (
    <Badge
      className="ai-badge"
      tabIndex={0}
      role="img"
      aria-label={tip}
      data-tip={tip}
      data-tip-side="top"
      title={web ? tip : undefined}
      onClick={(e) => e.stopPropagation()}
    >
      AI
    </Badge>
  );
}
