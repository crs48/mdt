import {
  lazy,
  Suspense,
  useCallback,
  useDeferredValue,
  useEffect,
  useRef,
  useState,
} from "react";
import { convertFileSrc, invoke, isTauri } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
const RichMarkdown = lazy(() =>
  import("./Markdown").then((module) => ({ default: module.Markdown })),
);
function Markdown({ body }: { body: string }) {
  return (
    <Suspense fallback={<pre className="plain-fallback">{body}</pre>}>
      <RichMarkdown body={body} />
    </Suspense>
  );
}
import type { Attachment, Cursor, Post, Snapshot } from "./types";

type View = "feed" | "network" | "library" | "profile";
type IconName =
  | "feed"
  | "network"
  | "library"
  | "profile"
  | "plus"
  | "arrow"
  | "file"
  | "check";
const paths: Record<IconName, string> = {
  feed: "M4 5h16M4 12h16M4 19h10",
  network: "M12 5v6m0 0-7 6m7-6 7 6M9 2h6v6H9zM2 16h6v6H2zM16 16h6v6h-6z",
  library: "M5 3h14v18H5zM8 7h8M8 11h8M8 15h5",
  profile: "M8 7a4 4 0 1 0 8 0 4 4 0 0 0-8 0M4 22v-3a8 8 0 0 1 16 0v3",
  plus: "M12 5v14M5 12h14",
  arrow: "M5 12h14m-6-6 6 6-6 6",
  file: "M6 2h8l4 4v16H6zM14 2v5h4",
  check: "m5 12 4 4L19 6",
};
function Icon({ name }: { name: IconName }) {
  return (
    <svg
      width="20"
      height="20"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.6"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      <path d={paths[name]} />
    </svg>
  );
}
const short = (s: string) => `${s.slice(0, 8)}…${s.slice(-4)}`;
const size = (n: number) =>
  n < 1024
    ? `${n} B`
    : n < 1024 * 1024
      ? `${Math.max(1, Math.round(n / 1024))} KB`
      : `${(n / 1024 / 1024).toFixed(1)} MB`;

export function App() {
  const [view, setView] = useState<View>("feed");
  const [data, setData] = useState<Snapshot>();
  const [body, setBody] = useState("");
  const previewBody = useDeferredValue(body);
  const [preview, setPreview] = useState(false);
  const [attachments, setAttachments] = useState<Attachment[]>([]);
  const [replyTo, setReplyTo] = useState<string | null>(null);
  const [following, setFollowing] = useState(false);
  const [busy, setBusy] = useState(false);
  const [notice, setNotice] = useState("");
  const [error, setError] = useState("");
  const [ticket, setTicket] = useState("");
  const [peer, setPeer] = useState("");
  const [name, setName] = useState("");
  const initialized = useRef(false);
  const draftTimer = useRef<ReturnType<typeof setTimeout> | undefined>(
    undefined,
  );
  const draftQueue = useRef<Promise<unknown>>(Promise.resolve());
  const editor = useRef<HTMLTextAreaElement>(null);
  const bytes = new TextEncoder().encode(body).length;

  const refresh = useCallback(
    async (cursor: Cursor | null = null) => {
      const next = await invoke<Snapshot>("snapshot", { cursor, following });
      setData(next);
      if (!initialized.current) {
        setBody(next.draft);
        setName(next.name);
        initialized.current = true;
      }
    },
    [following],
  );
  useEffect(() => {
    if (isTauri()) void refresh().catch((e) => setError(String(e)));
    else
      setError(
        "Open the native MDT app with pnpm desktop to use your local identity and peer network.",
      );
  }, [refresh]);
  useEffect(() => {
    if (!initialized.current) return;
    draftTimer.current = setTimeout(() => {
      draftQueue.current = draftQueue.current
        .catch(() => undefined)
        .then(() => invoke("save_setting", { key: "draft", value: body }));
      void draftQueue.current.catch((e) =>
        setError(`Could not save draft: ${e}`),
      );
    }, 350);
    return () => clearTimeout(draftTimer.current);
  }, [body]);

  async function action(task: () => Promise<void>) {
    if (busy) return;
    setBusy(true);
    setError("");
    setNotice("");
    try {
      await task();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }
  async function publish() {
    clearTimeout(draftTimer.current);
    await draftQueue.current;
    await invoke("publish", { body, replyTo, attachments });
    setBody("");
    setAttachments([]);
    setReplyTo(null);
    setPreview(false);
    await refresh();
    setNotice(
      "Published locally. Your post and attachments are ready to share with peers.",
    );
    // Start serving without making local publication depend on connectivity.
    void invoke<string>("peer_ticket")
      .then(setTicket)
      .catch((e) => setError(`Post saved; peer networking unavailable: ${e}`));
  }
  async function attachFiles() {
    const selected = await open({
      multiple: true,
      directory: false,
      title: "Attach images, videos, or files",
    });
    if (!selected) return;
    const paths = Array.isArray(selected) ? selected : [selected];
    if (paths.length + attachments.length > 8)
      throw new Error("Choose up to eight files per post.");
    const added: Attachment[] = [];
    for (const path of paths)
      added.push(await invoke<Attachment>("attach", { path }));
    setAttachments((current) => [
      ...new Map([...current, ...added].map((a) => [a.hash, a])).values(),
    ]);
  }
  async function exportPost(post: Post) {
    const path = await save({
      defaultPath: `${post.id.slice(0, 12)}.md`,
      filters: [{ name: "Markdown", extensions: ["md"] }],
    });
    if (path) {
      await invoke("export_post", { id: post.id, path });
      setNotice("Exported signed Markdown and available media.");
    }
  }
  async function saveMedia(attachment: Attachment) {
    const path = await save({ defaultPath: attachment.name });
    if (path) {
      await invoke("export_media", { hash: attachment.hash, path });
      setNotice("File saved.");
    }
  }
  async function importPost() {
    const path = await open({
      filters: [{ name: "MDT Markdown", extensions: ["md"] }],
    });
    if (typeof path === "string") {
      await invoke("import_post", { path });
      await refresh();
      setNotice("Signature verified. Imported into your local library.");
    }
  }
  const tabs: { view: View; label: string; icon: IconName }[] = [
    { view: "feed", label: "Home", icon: "feed" },
    { view: "network", label: "Your network", icon: "network" },
    { view: "library", label: "Library", icon: "library" },
    { view: "profile", label: "Your profile", icon: "profile" },
  ];

  return (
    <div className="shell">
      <aside className="sidebar">
        <a
          className="brand"
          href="#"
          onClick={(e) => {
            e.preventDefault();
            setView("feed");
          }}
          aria-label="MDT home"
        >
          <span className="brand-mark">m↓</span>
          <span>
            mdt<span className="brand-dot">.</span>
          </span>
        </a>
        <div className="sidebar-tag">MARKDOWN TWEET</div>
        <nav>
          {tabs.map((tab) => (
            <button
              key={tab.view}
              className={`nav-item ${view === tab.view ? "active" : ""}`}
              aria-current={view === tab.view ? "page" : undefined}
              onClick={() => setView(tab.view)}
            >
              <Icon name={tab.icon} />
              <span>{tab.label}</span>
            </button>
          ))}
        </nav>
        <button
          className="primary write-button"
          onClick={() => {
            setView("feed");
            setTimeout(() => editor.current?.focus(), 0);
          }}
        >
          <Icon name="plus" /> Write a post
        </button>
        <div className="sidebar-bottom">
          <div className="network-status">
            <span className="dot" />{" "}
            {ticket ? "Peer sharing is on" : "Local-first. Yours."}
          </div>
          <p>
            Words worth keeping.
            <br />A network worth sharing.
          </p>
          <span className="tiny">OPEN SOURCE · MIT · v0.1</span>
        </div>
        <button className="profile-button" onClick={() => setView("profile")}>
          <span className="avatar">
            {(data?.name || "M").slice(0, 1).toUpperCase()}
          </span>
          <span>
            <strong>{data?.name || "Your identity"}</strong>
            <small>{data ? short(data.author) : "Loading…"}</small>
          </span>
        </button>
      </aside>

      <main>
        <header className="page-header">
          <div>
            <span className="eyebrow">A LITTLE MORE OPEN</span>
            <h1>
              {view === "feed"
                ? "Your corner of the internet."
                : view === "network"
                  ? "Better, together."
                  : view === "library"
                    ? "Your words, portable."
                    : "An identity you own."}
            </h1>
          </div>
          <span className="header-badge">mdt / {view}</span>
        </header>
        {error ? (
          <div role="alert" className="notice error">
            {error}
            <button aria-label="Dismiss error" onClick={() => setError("")}>
              ×
            </button>
          </div>
        ) : null}
        {notice ? (
          <div role="status" className="notice">
            {notice}
            <button
              aria-label="Dismiss notification"
              onClick={() => setNotice("")}
            >
              ×
            </button>
          </div>
        ) : null}
        {view === "feed" ? (
          <>
            <section className="composer" aria-label="New post">
              <div className="composer-heading">
                <span className="avatar">
                  {(data?.name || "M")[0].toUpperCase()}
                </span>
                <strong>What’s on your mind?</strong>
                <span className="pill">Public post</span>
              </div>
              {replyTo ? (
                <div className="reply-label">
                  Replying to {short(replyTo)}{" "}
                  <button onClick={() => setReplyTo(null)}>Cancel</button>
                </div>
              ) : null}
              <div className="editor-tabs">
                <button
                  className={!preview ? "selected" : ""}
                  onClick={() => setPreview(false)}
                >
                  Write
                </button>
                <button
                  className={preview ? "selected" : ""}
                  onClick={() => setPreview(true)}
                >
                  Preview
                </button>
                <span>Markdown, diagrams & math</span>
              </div>
              {preview ? (
                <div className="preview">
                  <Markdown
                    body={previewBody || "*Your preview will appear here.*"}
                  />
                </div>
              ) : (
                <textarea
                  ref={editor}
                  aria-label="Post Markdown"
                  value={body}
                  disabled={busy}
                  onChange={(e) => setBody(e.target.value)}
                  placeholder={
                    "A thought, a sketch, a little discovery…\n\nMake it yours with Markdown."
                  }
                />
              )}
              {attachments.length ? (
                <ul className="attachment-list">
                  {attachments.map((a) => (
                    <li key={a.hash}>
                      <Icon name="file" />
                      <span>
                        {a.name} <small>{size(a.size)}</small>
                      </span>
                      <button
                        aria-label={`Remove ${a.name}`}
                        disabled={busy}
                        onClick={() =>
                          setAttachments((current) =>
                            current.filter((x) => x.hash !== a.hash),
                          )
                        }
                      >
                        ×
                      </button>
                    </li>
                  ))}
                </ul>
              ) : null}
              <div className="composer-footer">
                <button
                  className="text-button"
                  disabled={busy || !data}
                  onClick={() => void action(attachFiles)}
                >
                  <Icon name="plus" /> Attach media
                </button>
                <span className={bytes > 16384 ? "danger" : "muted"}>
                  {size(bytes)} / 16 KB
                </span>
                <button
                  className="primary"
                  disabled={
                    busy ||
                    !data ||
                    (!body.trim() && !attachments.length) ||
                    bytes > 16384
                  }
                  onClick={() => void action(publish)}
                >
                  {busy ? "Working…" : "Publish"} <Icon name="arrow" />
                </button>
              </div>
            </section>
            <div className="feed-tabs">
              <div>
                <button
                  className={!following ? "selected" : ""}
                  onClick={() => setFollowing(false)}
                >
                  Your feed
                </button>
                <button
                  className={following ? "selected" : ""}
                  onClick={() => setFollowing(true)}
                >
                  Following
                </button>
              </div>
              <button
                className="text-button"
                disabled={busy}
                onClick={() => void action(() => refresh())}
              >
                Refresh
              </button>
            </div>
            <div className="feed">
              {data?.feed.posts.length ? (
                data.feed.posts.map((post) => (
                  <article className="post" key={post.id}>
                    <div className="post-heading">
                      <span
                        className="avatar"
                        style={{
                          background: `#${post.metadata.author.slice(0, 6)}22`,
                        }}
                      >
                        {post.metadata.name.slice(0, 1).toUpperCase()}
                      </span>
                      <div>
                        <strong>{post.metadata.name}</strong>
                        <span className="post-key" title={post.metadata.author}>
                          {short(post.metadata.author)}
                        </span>
                      </div>
                      <time
                        dateTime={new Date(
                          post.metadata.created_at * 1000,
                        ).toISOString()}
                      >
                        {new Date(
                          post.metadata.created_at * 1000,
                        ).toLocaleDateString(undefined, {
                          month: "short",
                          day: "numeric",
                        })}
                      </time>
                    </div>
                    {post.metadata.source ? (
                      <p className="import-label">
                        Imported from {post.metadata.source.platform} · source
                        attribution supplied by importer
                      </p>
                    ) : null}
                    {post.metadata.reply_to ? (
                      <p className="reply-label">
                        Reply to {short(post.metadata.reply_to)}
                      </p>
                    ) : null}
                    <Markdown body={post.body} />
                    {post.metadata.attachments.map((a) => (
                      <div className="media-item" key={a.hash}>
                        {data.media[a.hash] &&
                        [
                          "image/png",
                          "image/jpeg",
                          "image/webp",
                          "image/gif",
                          "image/avif",
                        ].includes(a.mime) ? (
                          <img
                            loading="lazy"
                            src={convertFileSrc(data.media[a.hash])}
                            alt={a.name}
                          />
                        ) : null}
                        {data.media[a.hash] &&
                        ["video/mp4", "video/webm", "video/quicktime"].includes(
                          a.mime,
                        ) ? (
                          <video
                            controls
                            preload="metadata"
                            src={convertFileSrc(data.media[a.hash])}
                            aria-label={a.name}
                          />
                        ) : null}
                        <div className="file-row">
                          <Icon name="file" />
                          <span>
                            {a.name}
                            <small>
                              {size(a.size)} ·{" "}
                              {data.media[a.hash]
                                ? "Verified file"
                                : "Waiting for a peer with this file"}
                            </small>
                          </span>
                          <button
                            className="text-button"
                            disabled={!data.media[a.hash] || busy}
                            onClick={() => void action(() => saveMedia(a))}
                          >
                            Save
                          </button>
                        </div>
                      </div>
                    ))}
                    <div className="post-footer">
                      <button
                        className="text-button"
                        onClick={() => {
                          setReplyTo(post.id);
                          editor.current?.focus();
                          window.scrollTo({ top: 0, behavior: "smooth" });
                        }}
                      >
                        Reply
                      </button>
                      <button
                        className="text-button"
                        disabled={busy}
                        onClick={() => void action(() => exportPost(post))}
                      >
                        Export .md
                      </button>
                      {post.metadata.author !== data.author ? (
                        <button
                          className="text-button"
                          disabled={busy}
                          onClick={() =>
                            void action(async () => {
                              await invoke("follow", {
                                author: post.metadata.author,
                                name: post.metadata.name,
                                enabled: !data.contacts.some(
                                  (c) => c.author === post.metadata.author,
                                ),
                              });
                              await refresh();
                            })
                          }
                        >
                          {data.contacts.some(
                            (c) => c.author === post.metadata.author,
                          )
                            ? "Unfollow"
                            : "Follow"}
                        </button>
                      ) : null}
                      <span
                        className="verified"
                        title="The signature verifies this key signed the content. It does not verify the real-world identity or factual truth of the post."
                      >
                        <Icon name="check" /> Signature verified
                      </span>
                    </div>
                  </article>
                ))
              ) : (
                <section className="empty">
                  <span className="empty-symbol">✳</span>
                  <h2>A small beginning.</h2>
                  <p>
                    Write your first post, or connect with a friend.
                    <br />
                    Your feed lives here, on your device.
                  </p>
                  <button
                    className="secondary"
                    onClick={() => setView("network")}
                  >
                    Connect a peer <Icon name="arrow" />
                  </button>
                </section>
              )}
            </div>
            {data?.feed.next ? (
              <button
                className="secondary next-page"
                disabled={busy}
                onClick={() => void action(() => refresh(data.feed.next))}
              >
                Older posts <Icon name="arrow" />
              </button>
            ) : null}
          </>
        ) : null}

        {view === "network" ? (
          <section className="panel">
            <span className="section-number">01 / CONNECT</span>
            <h2>A direct line to your people.</h2>
            <p>
              Exchange a peer ticket to sync public posts and their attachments.
              Keep MDT open to offer your copies to other peers.
            </p>
            <label htmlFor="peer">A friend’s peer ticket</label>
            <textarea
              id="peer"
              className="ticket-input"
              placeholder="mdt1:…"
              value={peer}
              onChange={(e) => setPeer(e.target.value)}
            />
            <button
              className="primary"
              disabled={busy || !peer.trim()}
              onClick={() =>
                void action(async () => {
                  const result = await invoke<{
                    received: number;
                    media_received: number;
                    media_pending: number;
                    caught_up: boolean;
                  }>("sync_peer", { ticket: peer });
                  await refresh();
                  setNotice(
                    `Received ${result.received} posts and ${result.media_received} files. ${result.media_pending ? `${result.media_pending} files still need a peer with a copy.` : "Media is up to date."} ${result.caught_up ? "" : "Sync again to continue older history."}`,
                  );
                })
              }
            >
              Sync with peer <Icon name="arrow" />
            </button>
            <hr />
            <h3>Your peer ticket</h3>
            <p>
              Anyone with your ticket can request the public posts and media you
              hold.
            </p>
            <button
              className="secondary"
              disabled={busy}
              onClick={() =>
                void action(async () =>
                  setTicket(await invoke<string>("peer_ticket")),
                )
              }
            >
              {ticket ? "Refresh ticket" : "Start peer sharing"}
            </button>
            {ticket ? (
              <>
                <textarea
                  className="ticket-output"
                  aria-label="Your peer ticket"
                  value={ticket}
                  readOnly
                  onFocus={(e) => e.target.select()}
                />
                <button
                  className="text-button"
                  onClick={() =>
                    void action(async () => {
                      await navigator.clipboard.writeText(ticket);
                      setNotice("Peer ticket copied.");
                    })
                  }
                >
                  Copy ticket
                </button>
              </>
            ) : null}
          </section>
        ) : null}

        {view === "library" ? (
          <section className="panel">
            <span className="section-number">02 / KEEP</span>
            <h2>A post is a document.</h2>
            <p>
              Export any post as signed Markdown. Its images, videos, and files
              are saved beside it in a matching <code>.media</code> folder. Keep
              them together to carry the whole post.
            </p>
            <button
              className="primary"
              disabled={busy}
              onClick={() => void action(importPost)}
            >
              Import a signed .md <Icon name="plus" />
            </button>
            <hr />
            <h3>Your publishing record</h3>
            {data?.deliveries.length ? (
              <ul className="delivery-list">
                {data.deliveries.map((d) => (
                  <li key={`${d.post_id}:${d.destination}`}>
                    <code>{short(d.post_id)}</code>
                    <span>{d.destination.toUpperCase()}</span>
                    <span className="pill">{d.status}</span>
                  </li>
                ))}
              </ul>
            ) : (
              <p className="muted">
                New posts will appear here after you publish.
              </p>
            )}
            <p className="small">
              “Available” means saved locally and eligible for peer sharing. It
              does not promise that another device has a copy.
            </p>
          </section>
        ) : null}

        {view === "profile" ? (
          <section className="panel">
            <span className="section-number">03 / YOU</span>
            <h2>Your name. Your signature.</h2>
            <label htmlFor="display-name">Display name</label>
            <input
              id="display-name"
              value={name}
              maxLength={80}
              onChange={(e) => setName(e.target.value)}
            />
            <button
              className="primary"
              disabled={busy || !name.trim()}
              onClick={() =>
                void action(async () => {
                  await invoke("save_setting", { key: "name", value: name });
                  await refresh();
                  setNotice(
                    "Profile updated. Your new name will appear on future posts.",
                  );
                })
              }
            >
              Save profile
            </button>
            <hr />
            <h3>Your public key</h3>
            <p>
              Each post carries your signature. Anyone can verify it, even
              without MDT.
            </p>
            <code className="public-key">{data?.author}</code>
            <p className="small">
              This prototype stores your private key on this device in a
              restricted file. Key recovery and multi-device identity are still
              in development.
            </p>
            <hr />
            <h3>Connected platforms</h3>
            <p>
              X and Bluesky sign-in, history import, and cross-posting are
              planned. This build publishes to MDT.
            </p>
            <div className="provider-row">
              <span>𝕏 &nbsp; Twitter / X</span>
              <span className="pill">Coming next</span>
            </div>
            <div className="provider-row">
              <span>☁ &nbsp; Bluesky</span>
              <span className="pill">Coming next</span>
            </div>
          </section>
        ) : null}
        <footer className="page-footer">
          <span>Small files. Open possibilities.</span>
          <span>mdt.sh ↗</span>
        </footer>
      </main>
      <aside className="rightbar">
        <div className="field-note">
          <span className="eyebrow">THE FIELD NOTES</span>
          <div className="note-illustration">
            <span>hello, world.</span>
            <i>↗</i>
          </div>
          <h2>
            Good ideas
            <br />
            deserve to travel.
          </h2>
          <p>
            Plain Markdown. Verifiable signatures. Shared directly, with the
            files that belong to them.
          </p>
          <div className="note-rule" />
          <span className="tiny">YOURS TO WRITE. YOURS TO KEEP.</span>
        </div>
        <div className="right-detail">
          <span className="eyebrow">MADE FOR THE OPEN WEB</span>
          <p>
            MDT is independent, open-source software. There’s no central feed to
            ask permission from.
          </p>
          <div className="mini-stats">
            <span>
              <strong>01</strong> signed document
            </span>
            <span>
              <strong>∞</strong> possible connections
            </span>
          </div>
        </div>
      </aside>
    </div>
  );
}
