import { Seeding } from "./Seeding";
import {
  lazy,
  Suspense,
  useCallback,
  useDeferredValue,
  useEffect,
  useRef,
  useMemo,
  useState,
} from "react";
import { convertFileSrc, invoke, isTauri } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import {
  Avatar,
  Button,
  Field,
  FieldLabel,
  Input,
  Textarea,
  Separator,
  Tabs,
  TabsList,
  TabsTab,
  TabsPanel,
  SegmentedControl,
  SegmentedControlItem,
} from "./components/ui";
import { Notifications, useNotifications } from "./components/notifications";
import { ConnectedPlatforms } from "./ConnectedPlatforms";
import { Contacts } from "./Contacts";
import { CrosspostOptions, SocialDeliveries } from "./Crossposting";
import { Discovery } from "./Discovery";
import { PostContent, hasInlineMedia } from "./PostContent";
import { Revisions } from "./Revisions";
import { SetupProgress, type OnboardingState } from "./Onboarding";
const Vibe = lazy(() => import("./Vibe"));
const RichMarkdown = lazy(() =>
  import("./Markdown").then((module) => ({ default: module.Markdown })),
);
function Markdown({
  body,
  attachments,
}: {
  body: string;
  attachments?: Attachment[];
}) {
  return (
    <Suspense fallback={<pre className="plain-fallback">{body}</pre>}>
      <RichMarkdown body={body} attachments={attachments} />
    </Suspense>
  );
}
import type { Attachment, Cursor, Post, Snapshot } from "./types";

type View = "feed" | "network" | "library" | "profile" | "vibe";
type IconName =
  | "vibe"
  | "feed"
  | "network"
  | "library"
  | "profile"
  | "plus"
  | "arrow"
  | "file"
  | "check"
  | "reply";
const paths: Record<IconName, string> = {
  vibe: "m8 5-6 7 6 7m8-14 6 7-6 7M14 3l-4 18",
  feed: "M4 5h16M4 12h16M4 19h10",
  network: "M12 5v6m0 0-7 6m7-6 7 6M9 2h6v6H9zM2 16h6v6H2zM16 16h6v6h-6z",
  library: "M5 3h14v18H5zM8 7h8M8 11h8M8 15h5",
  profile: "M8 7a4 4 0 1 0 8 0 4 4 0 0 0-8 0M4 22v-3a8 8 0 0 1 16 0v3",
  plus: "M12 5v14M5 12h14",
  arrow: "M5 12h14m-6-6 6 6-6 6",
  file: "M6 2h8l4 4v16H6zM14 2v5h4",
  check: "m5 12 4 4L19 6",
  reply:
    "M21 11.5a8.4 8.4 0 0 1-.9 3.8 8.5 8.5 0 0 1-7.6 4.7 8.4 8.4 0 0 1-3.8-.9L3 21l1.9-5.7a8.4 8.4 0 0 1-.9-3.8 8.5 8.5 0 0 1 4.7-7.6 8.4 8.4 0 0 1 3.8-.9h.5a8.5 8.5 0 0 1 8 8v.5Z",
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

export function App({
  onboarding,
  onSetup,
}: {
  onboarding?: OnboardingState;
  onSetup: () => void;
}) {
  const [view, setView] = useState<View>("feed");
  const [data, setData] = useState<Snapshot>();
  const [body, setBody] = useState("");
  const previewBody = useDeferredValue(body);
  const [preview, setPreview] = useState(false);
  const [attachments, setAttachments] = useState<Attachment[]>([]);
  const [replyTo, setReplyTo] = useState<string | null>(null);
  const [following, setFollowing] = useState(false);
  const [busy, setBusy] = useState(false);
  const [destinations, setDestinations] = useState<string[]>([]);
  const [lastCrosspost, setLastCrosspost] = useState<string>();
  const [crosspostValid, setCrosspostValid] = useState(true);
  const publishRequest = useRef({ content: "", key: "" });
  const { toaster, setNotice, setError } = useNotifications();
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
  const articleMode = body.startsWith("# ");
  const mediaUrls = useMemo(
    () =>
      Object.fromEntries(
        Object.entries(data?.media ?? {}).map(([hash, path]) => [
          hash,
          convertFileSrc(path),
        ]),
      ),
    [data?.media],
  );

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
  }, [refresh, setError]);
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
  }, [body, setError]);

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
    const content = JSON.stringify({
      body,
      replyTo,
      attachments,
      destinations,
    });
    if (publishRequest.current.content !== content)
      publishRequest.current = { content, key: crypto.randomUUID() };
    const result = await invoke<{
      post: { id: string };
      unresolved_mentions: string[];
    }>("publish", {
      body,
      replyTo,
      attachments,
      destinations,
      idempotencyKey: publishRequest.current.key,
    });
    if (destinations.length) setLastCrosspost(result.post.id);
    setBody("");
    setAttachments([]);
    setReplyTo(null);
    setPreview(false);
    await refresh();
    setNotice(
      result.unresolved_mentions.length
        ? `Published locally. These Bluesky handles could not be verified and remain plain text: ${result.unresolved_mentions.join(", ")}.`
        : "Published locally. Your post and attachments are ready to share with peers.",
    );
    if (destinations.length)
      void invoke<Array<{ status: string }>>("deliver_post", {
        id: result.post.id,
      })
        .then(async (deliveries) => {
          await refresh();
          setNotice(
            deliveries.every((value) => value.status === "sent")
              ? "Published to your selected platforms."
              : "Your MDT post is saved. Check Crossposts below for each delivery result.",
          );
        })
        .catch((error) =>
          setError(`MDT post saved. Crossposting needs attention: ${error}`),
        );
    // Start serving without making local publication depend on connectivity.
    void invoke<string>("peer_ticket")
      .then(setTicket)
      .catch((e) => setError(`Post saved; peer networking unavailable: ${e}`));
  }
  async function attachFiles() {
    const selected = await open({
      fileAccessMode: "copy",
      multiple: true,
      directory: false,
      title: "Attach images, videos, or files",
    });
    if (!selected) return;
    const paths = Array.isArray(selected) ? selected : [selected];
    if (paths.length + attachments.length > 32)
      throw new Error("Choose up to 32 files per post.");
    const added: Attachment[] = [];
    for (const path of paths)
      added.push(await invoke<Attachment>("attach", { path }));
    setAttachments((current) => [
      ...new Map([...current, ...added].map((a) => [a.hash, a])).values(),
    ]);
  }
  async function exportPost(post: Post) {
    if (data?.mobile) {
      const result = await invoke<{ saved: boolean; missing_media: string[] }>(
        "mobile_export",
        { content: { kind: "post", id: post.id } },
      );
      if (result.saved)
        setNotice(
          result.missing_media.length
            ? `Bundle exported; ${result.missing_media.length} files are unavailable.`
            : "Exported signed post and media together.",
        );
      return;
    }
    const path = await save({
      defaultPath: `${post.id.slice(0, 12)}.md`,
      filters: [
        { name: "MDT Markdown", extensions: ["md", "mdt"] },
        { name: "MDT bundle", extensions: ["zip"] },
      ],
    });
    if (path) {
      const result = await invoke<{ missing_media: string[] }>("export_post", {
        id: post.id,
        path,
      });
      setNotice(
        result.missing_media.length
          ? `Exported signed post. ${result.missing_media.length} attachments are unavailable.`
          : "Exported signed post and media.",
      );
    }
  }
  async function saveMedia(attachment: Attachment) {
    if (data?.mobile) {
      const result = await invoke<{ saved: boolean }>("mobile_export", {
        content: {
          kind: "media",
          hash: attachment.hash,
          name: attachment.name,
        },
      });
      if (result.saved) setNotice("File saved.");
      return;
    }
    const path = await save({ defaultPath: attachment.name });
    if (path) {
      await invoke("export_media", { hash: attachment.hash, path });
      setNotice("File saved.");
    }
  }
  async function importPost() {
    const path = await open({
      fileAccessMode: "copy",
      filters: [
        { name: "MDT documents and bundles", extensions: ["md", "mdt", "zip"] },
      ],
    });
    if (typeof path === "string") {
      const result = await invoke<{ missing_media: string[] }>("import_post", {
        path,
      });
      await refresh();
      setNotice(
        result.missing_media.length
          ? `Signature verified. Imported locally; ${result.missing_media.length} attachments are unavailable.`
          : "Signature verified. Imported post and media into your local library.",
      );
    }
  }
  const tabs: { view: View; label: string; icon: IconName }[] = [
    { view: "feed", label: "Home", icon: "feed" },
    { view: "network", label: "Your network", icon: "network" },
    { view: "library", label: "Library", icon: "library" },
    { view: "vibe", label: "Vibe", icon: "vibe" },
    { view: "profile", label: "Your profile", icon: "profile" },
  ];

  return (
    <div className="shell">
      <aside className="sidebar">
        <Button
          className="brand"
          onClick={() => setView("feed")}
          aria-label="MDT home"
        >
          MDT
        </Button>
        <div className="sidebar-tag">Markdown Tweet</div>
        <nav aria-label="Main navigation">
          {tabs.map((tab) => (
            <Button
              key={tab.view}
              aria-label={tab.label}
              className={`nav-item ${view === tab.view ? "active" : ""}`}
              aria-current={view === tab.view ? "page" : undefined}
              onClick={() => setView(tab.view)}
            >
              <Icon name={tab.icon} />
              <span>{tab.label}</span>
            </Button>
          ))}
        </nav>
        <Button
          variant="primary"
          className={`write-button ${view === "vibe" ? "hide-in-vibe" : ""}`}
          aria-label="Write a post"
          onClick={() => {
            setView("feed");
            setPreview(false);
            setTimeout(() => editor.current?.focus(), 0);
          }}
        >
          <Icon name="plus" /> <span>New post</span>
        </Button>
        <div className="sidebar-bottom">
          <div className="network-status">
            <span className="dot" />{" "}
            {onboarding?.network.config.enabled
              ? onboarding.network.progress.status === "connected"
                ? "Network connected"
                : onboarding.network.progress.status === "needs_attention"
                  ? "Network needs attention"
                  : "Network connecting"
              : ticket
                ? "Peer sharing on"
                : "Local mode"}
          </div>
        </div>
        <Button className="profile-button" onClick={() => setView("profile")}>
          <Avatar name={data?.name || "M"} />
          <span>
            <strong>{data?.name || "Your identity"}</strong>
            <small>{data ? short(data.author) : "Loading…"}</small>
          </span>
        </Button>
      </aside>

      <main className={view === "feed" ? "timeline" : "settings"}>
        <header className="page-header">
          <div>
            <h1>
              {view === "feed"
                ? "Home"
                : view === "network"
                  ? "Network"
                  : view === "library"
                    ? "Library"
                    : view === "vibe"
                      ? "Vibe"
                      : "Profile"}
            </h1>
          </div>
          {view === "feed" ? (
            <Button
              variant="ghost"
              disabled={busy}
              onClick={() => action(() => refresh())}
            >
              Refresh
            </Button>
          ) : null}
        </header>
        {view === "feed" ? (
          <>
            <SetupProgress state={onboarding} />
            <div className="feed-tabs">
              <SegmentedControl
                aria-label="Feed filter"
                value={following ? "following" : "all"}
                onValueChange={(value) => setFollowing(value === "following")}
              >
                <SegmentedControlItem value="all">
                  Your feed
                </SegmentedControlItem>
                <SegmentedControlItem value="following">
                  Following
                </SegmentedControlItem>
              </SegmentedControl>
            </div>
            <section className="composer" aria-label="New post">
              <div className="composer-heading">
                <Avatar name={data?.name || "M"} />
                <strong>
                  {articleMode ? "Write an article" : "What’s on your mind?"}
                </strong>
                <span className="pill">Public post</span>
                {!body.trim() ? (
                  <Button
                    variant="ghost"
                    disabled={busy}
                    onClick={() => {
                      setBody("# Your title\n\nYour subtitle\n\n");
                      editor.current?.focus();
                    }}
                  >
                    Write an article
                  </Button>
                ) : null}
              </div>
              {replyTo ? (
                <div className="reply-label">
                  Replying to {short(replyTo)}{" "}
                  <Button onClick={() => setReplyTo(null)}>Cancel</Button>
                </div>
              ) : null}
              <Tabs
                value={preview ? "preview" : "write"}
                onValueChange={(value) => setPreview(value === "preview")}
              >
                <div className="editor-tabs">
                  <TabsList aria-label="Post editor">
                    <TabsTab value="write">Write</TabsTab>
                    <TabsTab value="preview">Preview</TabsTab>
                  </TabsList>
                  <span>Markdown, diagrams & math</span>
                </div>
                <TabsPanel value="write" keepMounted>
                  <Textarea
                    ref={editor}
                    aria-label={
                      articleMode ? "Article Markdown" : "Post Markdown"
                    }
                    className={articleMode ? "article-editor" : undefined}
                    value={body}
                    disabled={busy}
                    onValueChange={setBody}
                    placeholder={"Write a post in Markdown…"}
                  />
                </TabsPanel>
                <TabsPanel value="preview" className="preview">
                  <Markdown
                    body={previewBody || "*Your preview will appear here.*"}
                  />
                </TabsPanel>
              </Tabs>
              {attachments.length ? (
                <ul className="attachment-list">
                  {attachments.map((a) => (
                    <li key={a.hash}>
                      <Icon name="file" />
                      <span>
                        {a.name} <small>{size(a.size)}</small>
                      </span>
                      <Button
                        aria-label={`Remove ${a.name}`}
                        disabled={busy}
                        onClick={() =>
                          setAttachments((current) =>
                            current.filter((x) => x.hash !== a.hash),
                          )
                        }
                      >
                        ×
                      </Button>
                    </li>
                  ))}
                </ul>
              ) : null}
              <CrosspostOptions
                body={body}
                attachments={attachments}
                destinations={destinations}
                onChange={setDestinations}
                onValid={setCrosspostValid}
                refreshKey={data}
                disabled={busy}
                onConnect={() => setView("profile")}
              />
              <div className="composer-footer">
                <Button
                  variant="ghost"
                  disabled={busy || !data}
                  onClick={() => action(attachFiles)}
                >
                  <Icon name="plus" /> Attach media
                </Button>
                <span className={bytes > 262144 ? "danger" : "muted"}>
                  {size(bytes)} / 256 KiB
                </span>
                <Button
                  variant="primary"
                  disabled={
                    busy ||
                    !data ||
                    !crosspostValid ||
                    (!body.trim() && !attachments.length) ||
                    bytes > 262144
                  }
                  pendingAnnouncement="Publishing post"
                  onClick={() => action(publish)}
                >
                  {destinations.length
                    ? `Publish to ${destinations.length + 1} platforms`
                    : "Publish"}{" "}
                  <Icon name="arrow" />
                </Button>
              </div>
            </section>
            {lastCrosspost && (
              <SocialDeliveries
                postId={lastCrosspost}
                refreshKey={data}
                onError={setError}
              />
            )}
            <div className="feed">
              {data?.feed.posts.length ? (
                data.feed.posts.map((post) => (
                  <article className="post" key={post.id}>
                    <div className="post-heading">
                      <Avatar name={post.metadata.name} />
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
                          year:
                            new Date(
                              post.metadata.created_at * 1000,
                            ).getFullYear() !== new Date().getFullYear()
                              ? "numeric"
                              : undefined,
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
                    <PostContent
                      key={post.id}
                      body={post.body}
                      attachments={post.metadata.attachments}
                      media={mediaUrls}
                    />
                    <Revisions
                      post={post}
                      author={data.author}
                      onSaved={() => refresh()}
                    />
                    {post.metadata.attachments.map((a) => (
                      <div className="media-item" key={a.hash}>
                        {data.media[a.hash] &&
                        !hasInlineMedia(post.body, a.hash) &&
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
                        !hasInlineMedia(post.body, a.hash) &&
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
                          <Button
                            variant="ghost"
                            disabled={!data.media[a.hash] || busy}
                            onClick={() => action(() => saveMedia(a))}
                          >
                            Save
                          </Button>
                        </div>
                      </div>
                    ))}
                    <div className="post-footer">
                      <Button
                        variant="ghost"
                        onClick={() => {
                          setReplyTo(post.id);
                          setPreview(false);
                          setTimeout(() => editor.current?.focus(), 0);
                          window.scrollTo({ top: 0, behavior: "smooth" });
                        }}
                      >
                        <Icon name="reply" /> Reply
                      </Button>
                      <Button
                        variant="ghost"
                        disabled={busy}
                        onClick={() => action(() => exportPost(post))}
                      >
                        <Icon name="file" /> Export
                      </Button>
                      {post.metadata.author !== data.author ? (
                        <Button
                          variant="ghost"
                          disabled={busy}
                          onClick={() =>
                            action(async () => {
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
                        </Button>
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
                  <h2>A small beginning.</h2>
                  <p>
                    Write your first post, or connect with a friend.
                    <br />
                    Your feed lives here, on your device.
                  </p>
                  <Button
                    variant="secondary"
                    onClick={() => setView("network")}
                  >
                    Connect a peer <Icon name="arrow" />
                  </Button>
                </section>
              )}
            </div>
            {data?.feed.next ? (
              <Button
                variant="secondary"
                className="next-page"
                disabled={busy}
                onClick={() => action(() => refresh(data.feed.next))}
              >
                Older posts <Icon name="arrow" />
              </Button>
            ) : null}
          </>
        ) : null}

        {view === "vibe" ? (
          <Suspense fallback={<p className="panel">Loading Vibe…</p>}>
            <Vibe mobile={data?.mobile ?? false} />
          </Suspense>
        ) : null}
        {view === "network" ? (
          <section className="panel">
            <Discovery
              onChanged={refresh}
              onError={setError}
              onNotice={setNotice}
            />
            <Seeding />
            <h2>A direct line to your people.</h2>
            <p>
              Exchange a peer ticket to sync public posts and their attachments.
              Sharing follows your device’s seeding policy.
            </p>
            <Field>
              <FieldLabel>A friend’s peer ticket</FieldLabel>
              <Textarea
                id="peer"
                className="ticket-input"
                placeholder="mdt1:…"
                value={peer}
                onValueChange={setPeer}
              />
            </Field>
            <Button
              variant="primary"
              disabled={busy || !peer.trim()}
              onClick={() =>
                action(async () => {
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
            </Button>
            <Separator />
            <h3>Your peer ticket</h3>
            <p>
              When seeding is active, anyone with your ticket can request the
              public posts and media you hold.
            </p>
            <Button
              variant="secondary"
              disabled={busy}
              onClick={() =>
                action(async () =>
                  setTicket(await invoke<string>("peer_ticket")),
                )
              }
            >
              {ticket ? "Refresh ticket" : "Start peer sharing"}
            </Button>
            {ticket ? (
              <>
                <Textarea
                  className="ticket-output"
                  aria-label="Your peer ticket"
                  value={ticket}
                  readOnly
                  onFocus={(e) => e.target.select()}
                />
                <Button
                  variant="ghost"
                  onClick={() =>
                    action(async () => {
                      await navigator.clipboard.writeText(ticket);
                      setNotice("Peer ticket copied.");
                    })
                  }
                >
                  Copy ticket
                </Button>
              </>
            ) : null}
          </section>
        ) : null}

        {view === "library" ? (
          <section className="panel">
            <h2>Export and import</h2>
            <p>
              Export any post as signed Markdown. Its images, videos, and files
              are saved beside it in a matching <code>.media</code> folder. Keep
              them together to carry the whole post.
            </p>
            <Button
              variant="primary"
              disabled={busy}
              onClick={() => action(importPost)}
            >
              Import a signed .md <Icon name="plus" />
            </Button>
            <Separator />
            <h3>Your publishing record</h3>
            <SocialDeliveries refreshKey={data} onError={setError} />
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
            <h2>Profile details</h2>
            {!onboarding?.setup.provider && (
              <Button variant="primary" onClick={onSetup}>
                Connect an account and join MDT
              </Button>
            )}
            <Field>
              <FieldLabel>Display name</FieldLabel>
              <Input
                id="display-name"
                value={name}
                maxLength={80}
                onValueChange={setName}
              />
            </Field>
            <Button
              variant="primary"
              disabled={busy || !name.trim()}
              onClick={() =>
                action(async () => {
                  await invoke("save_setting", { key: "name", value: name });
                  await refresh();
                  setNotice(
                    "Profile updated. Your new name will appear on future posts.",
                  );
                })
              }
            >
              Save profile
            </Button>
            <Separator />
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
            <Separator />
            <Contacts />
            <Separator />
            <ConnectedPlatforms
              onChanged={refresh}
              onError={setError}
              onNotice={setNotice}
            />
          </section>
        ) : null}
      </main>
      <Notifications toaster={toaster} />
    </div>
  );
}
