import { lazy, Suspense, useState } from "react";
import { Button } from "./components/ui";
import { readAudience } from "./audience";
import type { Attachment } from "./types";
const Markdown = lazy(() =>
  import("./Markdown").then((module) => ({ default: module.Markdown })),
);

/** Keep long articles inexpensive to browse; render the complete Markdown on demand. */
export function PostContent({
  body,
  attachments,
  media,
  groupName,
  full = false,
}: {
  body: string;
  attachments: Attachment[];
  media?: Record<string, string>;
  groupName?: (id: string) => string;
  full?: boolean;
}) {
  const [expanded, setExpanded] = useState(full);
  const audience = readAudience(body);
  body = audience?.body ?? body;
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
      {audience && (
        <p className="import-label">
          Public · For {groupName?.(audience.id) ?? audience.id}
        </p>
      )}
      <Suspense fallback={<pre className="plain-fallback">{shown}</pre>}>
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
