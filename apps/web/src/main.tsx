import { AiBadge } from "../../desktop/src/AiBadge";
import { lazy, Suspense } from "react";
const Clips = lazy(() => import("../../desktop/src/clips/Clips"));
import { parseInvite } from "../../desktop/src/invites";
const Join = lazy(() => import("../../desktop/src/Join"));
import { useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { Avatar, Button, Input } from "../../desktop/src/components/ui";
import "../../desktop/src/style.css";
import "katex/dist/katex.min.css";
import "@fontsource-variable/inter";
import "../../desktop/src/theme.css";
import { Mark } from "../../desktop/src/Mark";
import "./web.css";

import { Attachments } from "./Attachments";
import { boundedBody } from "./verified-media";
import { fileBytes, maxFile, verifyPostBytes, type WebPost } from "./signature";
import { Directory } from "./Directory";
import { strip } from "../../desktop/src/display";
import {
  stripChoiceList,
  stripPromptHeading,
} from "../../desktop/src/questionMarker";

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
    void fetch(`/v1/posts/${id}`, {
      signal: AbortSignal.any([controller.signal, AbortSignal.timeout(30000)]),
      redirect: "error",
      credentials: "omit",
    })
      .then(async (response) => {
        if (!response.ok)
          throw new Error(
            "This post is unavailable here. It may be withdrawn or not cached.",
          );
        const result = await verifyPostBytes(
          await boundedBody(response, maxFile),
          id,
        );
        if (!controller.signal.aborted) setVerified(result);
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
  const interaction = post.metadata.interaction;
  const question = interaction?.kind === "question" ? interaction : null;
  const poll = question && question.mode !== "text" ? question : null;
  const prose = question ? strip(post.body) : post.body;
  const context = question
    ? stripPromptHeading(
        stripChoiceList(prose, question.options),
        question.prompt,
      )
    : prose;
  // Preserve any signed display prelude while removing exact fallback copies.
  const body = post.body.endsWith(prose)
    ? post.body.slice(0, post.body.length - prose.length) + context
    : post.body;
  return (
    <article className="public-post">
      <div className="post-heading">
        <Avatar name={post.metadata.name} />
        <div>
          <strong>{post.metadata.name}</strong>
          <AiBadge
            web
            ai={post.metadata.ai}
            feedback={post.metadata.feedback}
          />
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
      {question && (
        <div className="article-content markdown">
          <p className="small muted">
            {question.scope === "shared" ? "Shared" : "Independent"}{" "}
            {poll ? "poll" : "question"}
            {question.reuse_of && (
              <>
                {" · "}
                <a href={`/p/${question.reuse_of}`}>View referenced question</a>
              </>
            )}
          </p>
          <h1>{question.prompt}</h1>
        </div>
      )}
      <Attachments key={post.id} post={{ body, metadata: post.metadata }} />
      {poll && (
        <div className="markdown my-5">
          <strong>
            {poll.mode === "single"
              ? "Single-choice poll"
              : "Multiple-choice poll"}
          </strong>
          <ul>
            {poll.options.map(({ id, label }) => (
              <li key={id}>{label}</li>
            ))}
          </ul>
        </div>
      )}
      {interaction?.kind === "poll_report" && (
        <details>
          <summary>
            {interaction.question_ids.length === 1
              ? "Question covered by this report"
              : `${interaction.question_ids.length} question posts covered by this report`}
          </summary>
          <p className="small my-3">
            The signer supplied this list. The browser verifies the signature
            without checking each question or recounting responses.
          </p>
          <ul className="space-y-2 mb-5">
            {interaction.question_ids.map((id) => (
              <li key={id}>
                <a href={`/p/${id}`} title={id}>
                  {id === post.metadata.reply_to
                    ? "Parent question"
                    : "Question"}{" "}
                  <code>{id.slice(0, 12)}…</code>
                </a>
              </li>
            ))}
          </ul>
        </details>
      )}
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
