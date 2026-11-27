import { memo, useEffect, useId, useState } from "react";
import ReactMarkdown from "react-markdown";
import remarkGfm from "remark-gfm";
import remarkMath from "remark-math";
import rehypeKatex from "rehype-katex";
const remarkPlugins = [remarkGfm, remarkMath];
const rehypePlugins = [
  [rehypeKatex, { trust: false, strict: "error", maxExpand: 500, maxSize: 20 }],
] as Parameters<typeof ReactMarkdown>[0]["rehypePlugins"];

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
export const Markdown = memo(function Markdown({ body }: { body: string }) {
  return (
    <div className="markdown">
      <ReactMarkdown
        remarkPlugins={remarkPlugins}
        rehypePlugins={rehypePlugins}
        skipHtml
        components={{
          pre: ({ children }) => <div className="code-block">{children}</div>,
          code: ({ className, children }) =>
            className === "language-mermaid" ? (
              <Diagram source={String(children)} />
            ) : (
              <code className={className}>{children}</code>
            ),
          a: ({ children, href }) => (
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
          ),
          img: ({ alt }) => (
            <span className="remote-image">
              Image reference: {alt || "image"} · attach the file to share it
            </span>
          ),
        }}
      >
        {body}
      </ReactMarkdown>
    </div>
  );
});
