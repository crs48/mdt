import { Byline } from "./Byline";
import { strip, readDisplay, decorate } from "./display";
import "./rich.css";
import { lazy, Suspense, useState } from "react";
import { Button } from "./components/ui";
import { readAudience } from "./audience";
import type { Attachment } from "./types";
const Markdown = lazy(() =>
  import("./Markdown").then((module) => ({ default: module.Markdown })),
);

export const ARTICLE_THRESHOLD = 1800;
export function TextBudget({ text }: { text: string }) {
  const remaining = ARTICLE_THRESHOLD - strip(text).length;
  return (
    <span
      className="text-budget"
      data-over={remaining < 0}
      data-tip="Feed previews shorten text over 1,800 characters. Media can collapse separately."
    >
      {remaining < 0
        ? `${-remaining} over · shortened in feed`
        : `${remaining} chars before “Show more”`}
    </span>
  );
}

/** Keep long articles inexpensive to browse; render the complete Markdown on demand. */
export function PostContent({
  body: original,
  collapsed = false,
  attachments,
  media,
  groupName,
  full = false,
}: {
  body: string;
  collapsed?: boolean;
  attachments: Attachment[];
  media?: Record<string, string>;
  groupName?: (id: string) => string;
  full?: boolean;
}) {
  const audience = readAudience(original);
  const raw = audience?.body ?? original;
  const display = readDisplay(raw),
    body = strip(raw);
  const [expanded, setExpanded] = useState(full);

  const long = body.length > ARTICLE_THRESHOLD;
  const preview = body.slice(0, 1200);
  const boundary = preview.lastIndexOf("\n\n");
  const shown =
    long && !full && !expanded
      ? `${preview.slice(0, boundary > 300 ? boundary : preview.length)}\n\n…`
      : body;
  return (
    <div
      className={[
        "layout-" + (display.layout?.style ?? "default"),
        long || body.startsWith("# ") ? "article-content" : "",
      ].join(" ")}
      data-layout={display.layout?.name}
    >
      {audience && (
        <p className="import-label">
          Public · For {groupName?.(audience.id) ?? audience.id}
        </p>
      )}
      {display.credits && <Byline text={body} credits={display.credits} />}
      <Suspense fallback={<pre className="plain-fallback">{shown}</pre>}>
        <Markdown
          collapsed={collapsed}
          body={shown === body ? raw : decorate(shown, display)}
          attachments={attachments}
          media={media}
        />
      </Suspense>
      {long && !full && !collapsed ? (
        <Button
          variant="ghost"
          aria-expanded={expanded}
          onClick={() => setExpanded((value) => !value)}
        >
          {expanded ? "Show less" : "Show more"}
        </Button>
      ) : null}
    </div>
  );
}

export const hasInlineMedia = (body: string, hash: string) =>
  body.includes(`](media/${hash})`) ||
  body.includes(`](media/${hash} `) ||
  body.includes(`](<media/${hash}>)`);
