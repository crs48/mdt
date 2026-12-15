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

const FEED_LIMIT = 280;
const graphemes = new Intl.Segmenter(undefined, { granularity: "grapheme" });

// Match the conservative character weights in mdt-social's x_weight.
// Track a source offset too, so an expanded post always retains its exact Markdown.
function feedLength(text: string, stopAtOverflow = false) {
  if (/^[\x00-\x7f]*$/.test(text))
    return { count: text.length, end: Math.min(text.length, FEED_LIMIT) };
  let count = 0,
    end = 0;
  for (const { segment, index } of graphemes.segment(text)) {
    count += /^[\u0000-\u10ff\u2000-\u200d\u2010-\u201f\u2032-\u2037]+$/.test(
      segment,
    )
      ? segment.length
      : 2;
    if (count <= FEED_LIMIT) end = index + segment.length;
    else if (stopAtOverflow) break;
  }
  return { count, end };
}
export function TextBudget({ text }: { text: string }) {
  const remaining = FEED_LIMIT - feedLength(strip(text)).count;
  return (
    <span
      className="text-budget"
      data-over={remaining < 0}
      data-tip={`Feed previews shorten text over ${FEED_LIMIT} weighted characters. Media can collapse separately.`}
    >
      {remaining < 0
        ? `${-remaining} over · shortened in feed`
        : `${remaining} chars before “Show more”`}
    </span>
  );
}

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

  const { count, end } = feedLength(body, true);
  const long = count > FEED_LIMIT;
  const shown = long && !full && !expanded ? body.slice(0, end) + "…" : body;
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
      <Suspense fallback={<LoadingContent text={shown} />}>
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
