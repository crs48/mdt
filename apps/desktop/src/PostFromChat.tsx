import { useState } from "react";
import type { Message, Attribution } from "./vibe-client";
import { Button } from "./components/ui";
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

export default function PostFromChat({
  messages,
  index,
  names,
  writing,
  target,
  close,
}: {
  messages: Message[];
  index: number;
  names: string[];
  writing: Writing;
  target?: string | null;
  close: () => void;
}) {
  const answer = messages[index];
  const [draft, edit] = useState(answer.content);
  const [credit, setCredit] = useState(false);
  const [share, setShare] = useState(false);
  const [replace, setReplace] = useState(false);
  // Match the visible turns used for this answer. Never attach system instructions,
  // source posts, private imports, tool calls, or turns after the chosen reply.
  const [history, setHistory] = useState(() =>
    messages
      .slice(Math.max(0, index - 30), index)
      .map(
        (m) =>
          (m.role === "user" ? "Me" : "Vibe") + ": " + scrub(m.content, names),
      )
      .join("\n\n"),
  );
  const label = creditFor(answer.attribution);
  const transcript = share ? scrub(history, names) : "";
  const addition = [
    draft.trim(),
    credit ? "Assisted by " + label : "",
    transcript
      ? "Conversation excerpt\n\n" +
        transcript
          .split("\n")
          .map((line) => "> " + line)
          .join("\n")
      : "",
  ]
    .filter(Boolean)
    .join("\n\n");
  const result =
    writing.current && !replace
      ? writing.current + "\n\n" + addition
      : addition;
  const mismatch = target !== undefined && target !== writing.target;
  return (
    <div className="vd-scroll vd-feedback vd-post">
      <h2>
        {writing.target?.startsWith("quote:")
          ? "Quote post"
          : writing.target
            ? "Reply"
            : "Post"}
      </h2>
      <textarea
        aria-label="AI draft"
        value={draft}
        onChange={(e) => edit(e.target.value)}
      />
      <label>
        <input
          type="checkbox"
          checked={credit}
          onChange={(e) => setCredit(e.target.checked)}
        />{" "}
        Credit {label}
      </label>
      {index > 0 && (
        <label>
          <input
            type="checkbox"
            checked={share}
            onChange={(e) => setShare(e.target.checked)}
          />{" "}
          Include chat history
        </label>
      )}
      {share && (
        <>
          <p>
            These earlier turns will be visible to readers. Remove anything
            private. Automatic redaction can miss details.
          </p>
          <textarea
            aria-label="Shared conversation"
            value={history}
            onChange={(e) => setHistory(e.target.value)}
          />
        </>
      )}
      {writing.current && (
        <label>
          <input
            type="checkbox"
            checked={replace}
            onChange={(e) => setReplace(e.target.checked)}
          />{" "}
          Replace current draft instead of appending
        </label>
      )}
      <details open={share || credit}>
        <summary>Final Markdown</summary>
        <pre>{result}</pre>
      </details>
      {mismatch || writing.blocked ? (
        <p role="alert">
          {mismatch
            ? "Reopen the original composer to use this draft."
            : "Open an individual post or reply editor to insert this draft."}
        </p>
      ) : (
        <Button
          disabled={!draft.trim() || (share && !transcript)}
          onClick={() => {
            writing.insert(result);
            close();
          }}
        >
          Continue in editor
        </Button>
      )}
    </div>
  );
}
