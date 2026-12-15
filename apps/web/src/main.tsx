import { lazy, Suspense } from "react";
const Clips = lazy(() => import("../shared/clips/Clips"));
import { parseInvite } from "../shared/invites";
const Join = lazy(() => import("../shared/Join"));
import { useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { Avatar, Button, Input } from "../shared/components/ui";
import "../shared/style.css";
import "katex/dist/katex.min.css";
import "@fontsource-variable/inter";
import "../shared/theme.css";
import { Mark } from "../shared/Mark";
import "./web.css";

import { PostContent, hasInlineMedia } from "../shared/PostContent";
import { fileBytes, verify, type WebPost } from "./signature";
import { Directory } from "./Directory";

function PublicPost({ id }: { id: string }) {
  const [verified, setVerified] = useState<{ post: WebPost; suite: string }>();
  const [downloads, setDownloads] = useState<{ json: string; file?: string }>();
  useEffect(() => {
    if (!verified) return;
    const { post } = verified;
    const json = URL.createObjectURL(
      new Blob([JSON.stringify(post)], { type: "application/json" }),
    );
    const file = post.header
      ? URL.createObjectURL(
          new Blob([fileBytes(post)], { type: "text/markdown;charset=utf-8" }),
        )
      : undefined;
    setDownloads({ json, file });
    return () => {
      URL.revokeObjectURL(json);
      if (file) URL.revokeObjectURL(file);
    };
  }, [verified]);
  const [error, setError] = useState("");
  useEffect(() => {
    const controller = new AbortController();
    void fetch(`/v1/posts/${id}`, { signal: controller.signal })
      .then(async (response) => {
        if (!response.ok)
          throw new Error(
            "This post is unavailable here. It may be withdrawn or not cached.",
          );
        const post = (await response.json()) as WebPost;
        if (post.id !== id)
          throw new Error("The server returned a different post");
        const suite = await verify(post);
        if (!controller.signal.aborted) setVerified({ post, suite });
      })
      .catch((error) => {
        if (!controller.signal.aborted)
          setError(String(error.message ?? error));
      });
    return () => controller.abort();
  }, [id]);
  if (error) return <p role="alert">{error}</p>;
  if (!verified) return <p role="status">Loading and checking signature…</p>;
  const { post, suite } = verified;
  return (
    <article className="public-post">
      <div className="post-heading">
        <Avatar name={post.metadata.name} />
        <div>
          <strong>{post.metadata.name}</strong>
          <p className="small signature-suite">{suite}</p>
          <p className="small muted">
            {new Date(post.metadata.created_at * 1000).toLocaleString()}
          </p>
        </div>
      </div>
      {post.metadata.withdrawal ? (
        <p>
          This is a signed withdrawal notice for records by this signing key
          under post {post.metadata.withdrawal.root}. It requests removal from
          public discovery and serving; copies may still be retained.
        </p>
      ) : null}
      <PostContent
        key={post.id}
        body={post.body}
        attachments={post.metadata.attachments}
        full
        media={Object.fromEntries(
          post.metadata.attachments.map((a) => [a.hash, `/v1/media/${a.hash}`]),
        )}
      />
      {post.metadata.attachments.map((attachment) => (
        <figure key={attachment.hash}>
          {!hasInlineMedia(post.body, attachment.hash) &&
          /^image\/(png|jpeg|gif|webp|avif)$/.test(attachment.mime) ? (
            <img
              src={`/v1/media/${attachment.hash}`}
              alt={attachment.name}
              loading="lazy"
            />
          ) : !hasInlineMedia(post.body, attachment.hash) &&
            attachment.mime === "video/mp4" ? (
            <video
              controls
              preload="metadata"
              src={`/v1/media/${attachment.hash}`}
            />
          ) : null}
          <figcaption>
            <a href={`/v1/media/${attachment.hash}`} download={attachment.name}>
              {attachment.name} · {(attachment.size / 1024).toFixed(1)} KB
            </a>
          </figcaption>
        </figure>
      ))}
      <p className="small">Author signature verified in your browser.</p>
      {post.metadata.revision ? (
        <p className="small">
          This signed version references{" "}
          <a href={`/p/${post.metadata.revision.root}`}>
            an earlier original post
          </a>
          . The signature alone does not verify the full revision history.
        </p>
      ) : null}
      <details>
        <summary>Signed document</summary>
        <p className="small">
          A signature confirms the signing key and protects the document from
          changes.
        </p>
        <code>{post.metadata.author}</code>
        <p>
          <a href={downloads?.json} download={`${post.id}.json`}>
            Download signed JSON
          </a>
        </p>
        {downloads?.file && (
          <p>
            <a href={downloads.file} download={`${post.id}.mdt`}>
              Download signed MDT file
            </a>
          </p>
        )}
      </details>
    </article>
  );
}

function Home() {
  const [id, setId] = useState("");
  return (
    <>
      <h1>Posts you can keep.</h1>
      <p>Write Markdown. Share it peer to peer. Verify who signed it.</p>
      <p>
        MDT brings posts, files, diagrams and equations together in a public,
        portable format.
      </p>
      <form
        onSubmit={(event) => {
          event.preventDefault();
          if (/^[0-9a-f]{64}$/.test(id.trim()))
            location.assign(`/p/${id.trim()}`);
        }}
      >
        <label htmlFor="post-id">Open a post</label>
        <div className="post-search">
          <Input
            id="post-id"
            value={id}
            onValueChange={setId}
            placeholder="Paste a post’s 64-character ID"
          />
          <Button
            type="submit"
            variant="primary"
            disabled={!/^[0-9a-f]{64}$/.test(id.trim())}
          >
            Open
          </Button>
        </div>
      </form>
      <Directory />
      <section>
        <h2>Built for people and agents.</h2>
        <p>
          The desktop app and the <code>mdt</code> CLI share the same signed
          library. Query posts, publish Markdown, and connect your Bluesky, X
          and Substack history.
        </p>
        <p>
          MIT licensed open source. Native clients are in active development.
        </p>
      </section>
    </>
  );
}
function App() {
  const [url, setUrl] = useState(location.href);
  useEffect(() => {
    const change = () => setUrl(location.href);
    window.addEventListener("hashchange", change);
    return () => window.removeEventListener("hashchange", change);
  }, []);
  const invite = parseInvite(url);
  const native = invite && url.replace("https://", "mdt://join/");
  useEffect(() => {
    if (native && window.top === window.self && !document.hidden) {
      try {
        window.location.assign(native);
      } catch {
        /* Browser join stays available. */
      }
    }
  }, [native]);
  if (!invite && /^#(call|compose)=/.test(location.hash))
    return (
      <p role="alert">Invalid invitation. Ask the host for a fresh link.</p>
    );
  const handoff = native && (
    <div className="handoff">
      <a href={native}>Open in MDT</a> or join here in your browser
    </div>
  );
  if (invite?.kind === "call")
    return (
      <Suspense fallback="Opening call…">
        {handoff}
        <Clips key={url} token={invite.token} />
      </Suspense>
    );
  const id = location.pathname.match(/^\/p\/([0-9a-f]{64})$/)?.[1];
  return (
    <div className="public-web">
      <header>
        <a href="/" className="public-brand">
          <Mark /> Markdown Tweet
        </a>
        <a href="/v1/info">Network info</a>
      </header>
      <main>
        {invite?.kind === "compose" ? (
          <Suspense fallback="Opening draft…">
            {handoff}
            <Join key={url} token={invite.token} />
          </Suspense>
        ) : id ? (
          <PublicPost id={id} />
        ) : (
          <Home />
        )}
      </main>
      <footer>Public posts. Portable signatures. Your data.</footer>
    </div>
  );
}
createRoot(document.getElementById("root")!).render(<App />);
