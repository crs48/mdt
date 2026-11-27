import { memo, useEffect, useId, useState, type ReactNode } from "react";
import ReactMarkdown, { defaultUrlTransform } from "react-markdown";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { Button } from "./components/ui";
import type { Attachment } from "./types";
import remarkGfm from "remark-gfm";
import remarkMath from "remark-math";
import rehypeKatex from "rehype-katex";
const emptyAttachments: Attachment[] = [];
const emptyMedia: Record<string, string> = {};
const remarkPlugins = [remarkGfm, remarkMath];
const rehypePlugins = [
  [rehypeKatex, { trust: false, strict: "error", maxExpand: 500, maxSize: 20 }],
] as Parameters<typeof ReactMarkdown>[0]["rehypePlugins"];

const legacyAlias = /^mdt:\/\/alias\/x\/[0-9a-f]{64}(?:\?account=[0-9]+)?$/;
type AliasResolution = {
  status: string;
  detail: string;
  author: string | null;
  bluesky_did: string | null;
  x_handle: string | null;
};
function LegacyAlias({ url, children }: { url: string; children: ReactNode }) {
  const [result, setResult] = useState<AliasResolution>();
  const [error, setError] = useState("");
  return (
    <span className="legacy-alias">
      <Button
        variant="ghost"
        className="alias-button"
        title="Resolve legacy X alias"
        onClick={async () => {
          try {
            setError("");
            if (!isTauri()) {
              setResult({
                status: "unresolved",
                detail:
                  "Open this post in MDT to resolve its imported X alias.",
                author: null,
                bluesky_did: null,
                x_handle: null,
              });
              return;
            }
            setResult(
              await invoke<AliasResolution>("resolve_x_alias", { url }),
            );
          } catch (error) {
            setError(String(error));
          }
        }}
      >
        {children}
        <span className="alias-marker"> X alias</span>
      </Button>
      {result ? (
        <span className="alias-result" role="status">
          {result.detail}
          {result.bluesky_did ? (
            <>
              {" "}
              <a
                href={`https://bsky.app/profile/${result.bluesky_did}`}
                target="_blank"
                rel="noreferrer noopener"
              >
                Open linked Bluesky profile
              </a>
            </>
          ) : null}
          {result.author ? (
            <code> MDT {result.author.slice(0, 12)}…</code>
          ) : null}
          <Button
            variant="ghost"
            onClick={() => setResult(undefined)}
            aria-label="Dismiss alias details"
          >
            Close
          </Button>
        </span>
      ) : null}
      {error ? (
        <span className="alias-result" role="alert">
          {error}
        </span>
      ) : null}
    </span>
  );
}

function Diagram({ source }: { source: string }) {
  const id = useId().replace(/[^a-zA-Z0-9]/g, "");
  const [diagram, setDiagram] = useState<{ svg?: string; error?: string }>({});
  useEffect(() => {
    let active = true;
    if (source.length > 8000) {
      setDiagram({ error: "Diagram exceeds the rendering limit." });
      return;
    }
    void import("mermaid")
      .then(async ({ default: mermaid }) => {
        mermaid.initialize({
          startOnLoad: false,
          securityLevel: "strict",
          maxTextSize: 8000,
          maxEdges: 100,
          suppressErrorRendering: true,
          theme: "neutral",
          flowchart: { htmlLabels: false },
        });
        const { svg } = await mermaid.render(`diagram${id}`, source);
        if (active) setDiagram({ svg });
      })
      .catch(() => {
        if (active)
          setDiagram({ error: "This diagram could not be rendered." });
      });
    return () => {
      active = false;
    };
  }, [source, id]);
  if (diagram.error)
    return (
      <pre>
        {diagram.error}
        {"\n"}
        {source}
      </pre>
    );
  return diagram.svg ? (
    <img
      className="diagram"
      alt="Mermaid diagram"
      src={`data:image/svg+xml;charset=utf-8,${encodeURIComponent(diagram.svg)}`}
    />
  ) : (
    <p className="muted">Rendering diagram…</p>
  );
}
export const Markdown = memo(function Markdown({
  body,
  attachments = emptyAttachments,
  media = emptyMedia,
}: {
  body: string;
  attachments?: Attachment[];
  media?: Record<string, string>;
}) {
  return (
    <div className="markdown">
      <ReactMarkdown
        remarkPlugins={remarkPlugins}
        rehypePlugins={rehypePlugins}
        skipHtml
        urlTransform={(url) =>
          legacyAlias.test(url) ? url : defaultUrlTransform(url)
        }
        components={{
          pre: ({ children }) => <div className="code-block">{children}</div>,
          code: ({ className, children }) =>
            className === "language-mermaid" ? (
              <Diagram source={String(children)} />
            ) : (
              <code className={className}>{children}</code>
            ),
          a: ({ children, href }) => {
            const attachment = attachments.find(
              (a) => href === `media/${a.hash}`,
            );
            if (attachment) {
              const url = media[attachment.hash];
              if (!url)
                return <span>{children} · file not available locally</span>;
              return (
                <span className="inline-media">
                  {["video/mp4", "video/webm", "video/quicktime"].includes(
                    attachment.mime,
                  ) ? (
                    <video
                      src={url}
                      controls
                      preload="metadata"
                      aria-label={attachment.name}
                    />
                  ) : null}
                  {[
                    "audio/mpeg",
                    "audio/mp4",
                    "audio/ogg",
                    "audio/wav",
                  ].includes(attachment.mime) ? (
                    <audio
                      src={url}
                      controls
                      preload="metadata"
                      aria-label={attachment.name}
                    />
                  ) : null}
                  <a href={url} download={attachment.name}>
                    {children}
                  </a>
                </span>
              );
            }
            return href && legacyAlias.test(href) ? (
              <LegacyAlias url={href}>{children}</LegacyAlias>
            ) : (
              <a
                href={
                  href?.startsWith("https://") || href?.startsWith("http://")
                    ? href
                    : undefined
                }
                target="_blank"
                rel="noreferrer noopener"
              >
                {children}
              </a>
            );
          },
          img: ({ alt, src }) => {
            const attachment = attachments.find(
              (a) => src === `media/${a.hash}`,
            );
            const url = attachment && media[attachment.hash];
            return attachment &&
              url &&
              /^image\/(png|jpeg|webp|gif|avif)$/.test(attachment.mime) ? (
              <img
                className="inline-image"
                loading="lazy"
                src={url}
                alt={alt || attachment.name}
              />
            ) : (
              <span className="remote-image">
                {attachment
                  ? "Attached image not available here"
                  : "External image reference"}
                : {alt || "image"}
              </span>
            );
          },
        }}
      >
        {body}
      </ReactMarkdown>
    </div>
  );
});
