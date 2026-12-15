import { lazy, Suspense, useState } from "react";
import { Button } from "./components/ui";
import type { Attachment } from "./types";
const Markdown = lazy(() =>
  import("./Markdown").then((module) => ({ default: module.Markdown })),
);

// Render the composer's short headings, option lists and answer labels on the
// first frame, while the full Markdown and math renderer loads.
function LoadingContent({ text }: { text: string }) {
  const heading = /^# (.+?)(?:\n\n(- .+(?:\n- .+)*))?$/.exec(text);
  if (heading)
    return (
      <div className="markdown">
        <h1>{heading[1]}</h1>
        {heading[2] && (
          <ul>
            {heading[2].split("\n").map((line, index) => (
              <li key={index}>{line.slice(2)}</li>
            ))}
          </ul>
        )}
      </div>
    );
  const answer = /^\*\*(My answer: .+)\*\*(?:\n\n([\s\S]+))?$/.exec(text);
  if (answer)
    return (
      <div className="markdown">
        <p>
          <strong>{answer[1]}</strong>
        </p>
        {answer[2] && <p>{answer[2]}</p>}
      </div>
    );
  return <pre className="plain-fallback">{text}</pre>;
}

/** Keep long articles inexpensive to browse; render the complete Markdown on demand. */
export function PostContent({
  body,
  attachments,
  media,
  full = false,
}: {
  body: string;
  attachments: Attachment[];
  media?: Record<string, string>;
  full?: boolean;
}) {
  const [expanded, setExpanded] = useState(full);
  const long = body.length > 1800;
  const preview = body.slice(0, 1200);
  const boundary = preview.lastIndexOf("\n\n");
  const shown =
    long && !expanded
      ? `${preview.slice(0, boundary > 300 ? boundary : preview.length)}\n\n…`
      : body;
  return (
    <div
      className={long || body.startsWith("# ") ? "article-content" : undefined}
    >
      <Suspense fallback={<LoadingContent text={shown} />}>
        <Markdown body={shown} attachments={attachments} media={media} />
      </Suspense>
      {long && !full ? (
        <Button
          variant="ghost"
          aria-expanded={expanded}
          onClick={() => setExpanded((value) => !value)}
        >
          {expanded ? "Show less" : "Read full article"}
        </Button>
      ) : null}
    </div>
  );
}

export const hasInlineMedia = (body: string, hash: string) =>
  body.includes(`](media/${hash})`) ||
  body.includes(`](media/${hash} `) ||
  body.includes(`](<media/${hash}>)`);
