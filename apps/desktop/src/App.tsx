import { Circles, circleAddress } from "./Circles";
import { readAudience } from "./audience";
import { Seeding } from "./Seeding";
import {
  lazy,
  Suspense,
  useCallback,
  useDeferredValue,
  useEffect,
  useLayoutEffect,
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
import { PostActions } from "./PostActions";
import { QuickActions } from "./QuickActions";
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
  const [composing, setComposing] = useState(false);
  const [savedDraft, setSavedDraft] = useState("");
  const [failedDraft, setFailedDraft] = useState<string | null>(null);
  const [attachments, setAttachments] = useState<Attachment[]>([]);
  const [replyTo, setReplyTo] = useState<string | null>(null);
  const [circleId, setCircleId] = useState("");
  const [replyAudience, setReplyAudience] = useState("");
  const targeted = !!(circleId || replyAudience);
  const [following, setFollowing] = useState(false);
  const [busy, setBusy] = useState(false);
  const [destinations, setDestinations] = useState<string[]>([]);
  const [lastCrosspost, setLastCrosspost] = useState<string>();
  const [crosspostValid, setCrosspostValid] = useState(true);
  const pendingAction = useRef(false);
  const snapshotRequest = useRef(0);
  const currentFilter = useRef(following);
  useLayoutEffect(() => {
    currentFilter.current = following;
  }, [following]);
  const scrollPositions = useRef<Partial<Record<View, number>>>({});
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
  const expanded = composing || !!body || !!attachments.length || !!replyTo;
  const canPublish =
    !busy &&
    !!data &&
    (targeted || crosspostValid) &&
    (!!body.trim() || !!attachments.length) &&
    bytes <= 262144;

  function audienceName(id: string) {
    const joined = data?.circles.filter((c) => !c.pending && c.id === id);
    return joined?.length === 1 ? circleAddress(joined[0]) : id;
  }
  function navigate(next: View) {
    if (next === view) return;
    scrollPositions.current[view] = window.scrollY;
    setView(next);
  }
  useLayoutEffect(() => {
    window.scrollTo({
      top: scrollPositions.current[view] ?? 0,
      behavior: "instant",
    });
  }, [view]);
  function compose(reply: string | null = null, audience = "") {
    setReplyAudience(audience);
    if (reply) setCircleId("");
    navigate("feed");
    setComposing(true);
    setReplyTo(reply);
    setPreview(false);
    requestAnimationFrame(() => {
      editor.current?.focus({ preventScroll: true });
      window.scrollTo({ top: 0, behavior: "instant" });
    });
  }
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
      // An earlier crosspost may finish after the user switches feed filters.
      if (following !== currentFilter.current) return;
      const request = ++snapshotRequest.current;
      const next = await invoke<Snapshot>("snapshot", { cursor, following });
      if (
        request !== snapshotRequest.current ||
        following !== currentFilter.current
      )
        return;
      setData((current) =>
        cursor && current
          ? {
              ...next,
              media: { ...current.media, ...next.media },
              feed: {
                ...next.feed,
                posts: [
                  ...new Map(
                    [...current.feed.posts, ...next.feed.posts].map((post) => [
                      post.id,
                      post,
                    ]),
                  ).values(),
                ],
              },
            }
          : next,
      );
      if (!initialized.current) {
        if (next.draft) {
          const saved = localStorage.getItem(
            "mdt-draft-audience-" + next.author,
          );
          if (saved) {
            const target = JSON.parse(saved);
            setCircleId(target.circleId ?? "");
            setReplyTo(target.replyTo ?? null);
            setReplyAudience(target.replyAudience ?? "");
          }
        }
        setBody(next.draft);
        setSavedDraft(next.draft);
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
  const knownCircles = useRef("");
  knownCircles.current = JSON.stringify(data?.circles ?? []);
  useEffect(() => {
    if (!isTauri()) return;
    let cancelled = false;
    const poll = async () => {
      if (document.hidden) return;
      const circles = await invoke<Snapshot["circles"]>("network_request", {
        request: { method: "circles" },
      });
      if (!cancelled && JSON.stringify(circles) !== knownCircles.current)
        await refresh();
    };
    const update = () => {
      void poll().catch(() => {});
    };
    const timer = window.setInterval(update, 15000);
    window.addEventListener("focus", update);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
      window.removeEventListener("focus", update);
    };
  }, [refresh]);
  useEffect(() => {
    if (!initialized.current) return;
    draftTimer.current = setTimeout(() => {
      draftQueue.current = draftQueue.current
        .catch(() => undefined)
        .then(async () => {
          await invoke("save_setting", { key: "draft", value: body });
          setSavedDraft(body);
          setFailedDraft(null);
        });
      void draftQueue.current.catch((e) => {
        setFailedDraft(body);
        setError(`Could not save draft: ${e}`);
      });
    }, 350);
    return () => clearTimeout(draftTimer.current);
  }, [body, setError]);

  async function action(task: () => Promise<void>) {
    if (pendingAction.current) return;
    pendingAction.current = true;
    setBusy(true);
    setError("");
    setNotice("");
    try {
      await task();
    } catch (e) {
      setError(String(e));
      if (task === publish)
        requestAnimationFrame(() =>
          editor.current?.focus({ preventScroll: true }),
        );
    } finally {
      pendingAction.current = false;
      setBusy(false);
    }
  }
  useEffect(() => {
    if (data?.author)
      localStorage.setItem(
        "mdt-draft-audience-" + data.author,
        JSON.stringify({ circleId, replyTo, replyAudience }),
      );
  }, [data?.author, circleId, replyTo, replyAudience]);
  async function publish() {
    clearTimeout(draftTimer.current);
    // Flush the latest text so a fast, failed publish still leaves a saved draft.
    draftQueue.current = draftQueue.current
      .catch(() => undefined)
      .then(async () => {
        await invoke("save_setting", { key: "draft", value: body });
        setSavedDraft(body);
        setFailedDraft(null);
      });
    // The publish command can still save the signed file if draft saving fails.
    await draftQueue.current.catch(() => setFailedDraft(body));
    const content = JSON.stringify({
      body,
      replyTo,
      attachments,
      destinations: targeted ? [] : destinations,
      circleId: circleId || null,
    });
    if (publishRequest.current.content !== content)
      publishRequest.current = { content, key: crypto.randomUUID() };
    const result = await invoke<{
      post: Post;
      unresolved_mentions: string[];
    }>("publish", {
      body,
      replyTo,
      attachments,
      destinations: targeted ? [] : destinations,
      circleId: circleId || null,
      idempotencyKey: publishRequest.current.key,
    });
    if (!targeted && destinations.length) setLastCrosspost(result.post.id);
    setBody("");
    setAttachments([]);
    setCircleId("");
    setReplyAudience("");
    setReplyTo(null);
    setPreview(false);
    setComposing(false);
    setSavedDraft("");
    // The native command has committed the signed file. Show it immediately;
    // refreshing caches and delivering remote copies are separate operations.
    ++snapshotRequest.current;
    setData((current) =>
      current
        ? {
            ...current,
            draft: "",
            feed: following
              ? current.feed
              : {
                  ...current.feed,
                  posts: [
                    result.post,
                    ...current.feed.posts.filter(
                      (post) => post.id !== result.post.id,
                    ),
                  ],
                },
          }
        : current,
    );
    void refresh().catch((error) =>
      setError(`Post saved. Could not refresh the feed: ${error}`),
    );
    setNotice(
      result.unresolved_mentions.length
        ? `Published locally. These Bluesky handles could not be verified and remain plain text: ${result.unresolved_mentions.join(", ")}.`
        : "Posted to MDT. Saved on this device and ready to share.",
    );
    if (destinations.length)
      void invoke<Array<{ status: string }>>("deliver_post", {
        id: result.post.id,
      })
        .then((deliveries) => {
          void refresh().catch((error) =>
            setError(
              `Crossposts processed. Could not refresh the feed: ${error}`,
            ),
          );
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
          onClick={() => navigate("feed")}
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
              onClick={() => navigate(tab.view)}
            >
              <Icon name={tab.icon} />
              <span>{tab.label}</span>
            </Button>
          ))}
        </nav>
        <Button
          variant="primary"
          className={`write-button ${view === "vibe" ? "hide-in-vibe" : ""} ${view === "feed" && expanded ? "hide-while-writing" : ""}`}
          aria-label="Write a post"
          onClick={() => compose()}
        >
          <Icon name="plus" /> <span>New post</span>
        </Button>
        <div className="sidebar-bottom">
          <div className="network-status">
            <span className="dot" />{" "}
            {onboarding?.network.config.enabled
              ? onboarding.network.progress.status === "connected"
                ? "Network connected"
                : onboarding.network.progress.status === "fallback"
                  ? "Bluesky fallback"
                  : onboarding.network.progress.status === "needs_attention"
                    ? "Network needs attention"
                    : "Network connecting"
              : ticket
                ? "Peer sharing on"
                : "Local mode"}
          </div>
        </div>
        <Button className="profile-button" onClick={() => navigate("profile")}>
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
          <div className="page-actions">
            <QuickActions
              actions={[
                {
                  id: "compose",
                  label: "New post",
                  detail: "Write in Markdown",
                  keywords: ["write", "compose", "tweet"],
                  run: () => compose(),
                },
                ...tabs.map((tab) => ({
                  id: tab.view,
                  label: tab.label,
                  detail: "Go to",
                  run: () => navigate(tab.view),
                })),
                {
                  id: "import",
                  label: "Import a document",
                  detail: "MDT or bundle",
                  keywords: ["file", "markdown"],
                  run: () => {
                    void action(importPost);
                  },
                },
              ]}
            />
            {view === "feed" ? (
              <Button
                variant="ghost"
                disabled={busy}
                onClick={() => action(() => refresh())}
              >
                Refresh
              </Button>
            ) : null}
          </div>
        </header>
        {view === "feed" ? (
          <>
            <SetupProgress state={onboarding} />
            {data?.circles.some((c) => c.pending) && (
              <Button onClick={() => navigate("network")}>
                Review circle invitations (
                {data.circles.filter((c) => c.pending).length})
              </Button>
            )}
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
            <section
              className={`composer ${expanded ? "is-expanded" : "is-compact"}`}
              aria-label="New post"
              onKeyDown={(event) => {
                if (
                  (event.metaKey || event.ctrlKey) &&
                  !event.altKey &&
                  !event.shiftKey &&
                  event.key === "Enter" &&
                  !event.nativeEvent.isComposing
                ) {
                  event.preventDefault();
                  if (canPublish) void action(publish);
                }
              }}
            >
              <div className="composer-heading">
                <Avatar name={data?.name || "M"} />
                <strong>
                  {articleMode ? "Write an article" : data?.name || "You"}
                </strong>
                <span className="composer-audience">
                  Public
                  {replyAudience ? " · For " + audienceName(replyAudience) : ""}
                </span>
                {!replyTo && (
                  <select
                    aria-label="Intended audience"
                    disabled={busy}
                    value={circleId}
                    onChange={(e) => setCircleId(e.target.value)}
                  >
                    <option value="">Everyone</option>
                    {data?.circles
                      .filter((c) => !c.pending)
                      .map((c) => (
                        <option key={c.owner + c.id} value={c.id}>
                          {circleAddress(c)}
                        </option>
                      ))}
                  </select>
                )}
                {circleId &&
                  !replyTo &&
                  data?.circles
                    .filter((c) => c.id === circleId && !c.pending)
                    .map((c) => (
                      <details key={c.owner + c.id}>
                        <summary>
                          Who’s in this circle? ({c.members.length})
                        </summary>
                        <ul>
                          {c.members.map((m) => (
                            <li key={m.author} title={m.author}>
                              {m.name || short(m.author)}
                            </li>
                          ))}
                        </ul>
                      </details>
                    ))}
                {expanded && !body.trim() ? (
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
                  <Button
                    onClick={() => {
                      setReplyTo(null);
                      setReplyAudience("");
                    }}
                  >
                    Cancel
                  </Button>
                </div>
              ) : null}
              <Tabs
                value={preview ? "preview" : "write"}
                onValueChange={(value) => setPreview(value === "preview")}
              >
                <div className="editor-tabs" hidden={!expanded}>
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
                    onFocus={() => setComposing(true)}
                    onBlur={(event) => {
                      if (
                        !event.currentTarget
                          .closest(".composer")
                          ?.contains(event.relatedTarget)
                      )
                        setComposing(false);
                    }}
                    placeholder="What’s on your mind?"
                    rows={expanded ? 4 : 2}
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
              <div hidden={!expanded} className="composer-tools">
                {!targeted && (
                  <CrosspostOptions
                    body={body}
                    attachments={attachments}
                    destinations={destinations}
                    onChange={setDestinations}
                    onValid={setCrosspostValid}
                    refreshKey={data}
                    disabled={busy}
                    onConnect={() => navigate("profile")}
                  />
                )}
                <div className="composer-footer">
                  <Button
                    variant="ghost"
                    disabled={busy || !data}
                    onClick={() => action(attachFiles)}
                  >
                    <Icon name="plus" /> Attach media
                  </Button>
                  <span className="draft-status" role="status">
                    {bytes > 240000
                      ? `${size(bytes)} / 256 KiB`
                      : body
                        ? failedDraft === body
                          ? "Text not saved"
                          : savedDraft === body
                            ? "Text saved"
                            : "Saving text…"
                        : "Markdown supported"}
                  </span>
                  <Button
                    variant="primary"
                    disabled={!canPublish}
                    title="Publish (⌘/Ctrl + Enter)"
                    pendingAnnouncement="Publishing post"
                    onClick={() => action(publish)}
                  >
                    {!targeted && destinations.length
                      ? `Publish to ${destinations.length + 1} platforms`
                      : "Publish"}{" "}
                    <Icon name="arrow" />
                  </Button>
                </div>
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
                      groupName={audienceName}
                      body={post.body}
                      attachments={post.metadata.attachments}
                      media={mediaUrls}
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
                    <PostActions
                      post={post}
                      author={data.author}
                      following={data.contacts.some(
                        (contact) => contact.author === post.metadata.author,
                      )}
                      disabled={busy}
                      onExport={() => action(() => exportPost(post))}
                      onFollow={() =>
                        action(async () => {
                          await invoke("follow", {
                            author: post.metadata.author,
                            name: post.metadata.name,
                            enabled: !data.contacts.some(
                              (contact) =>
                                contact.author === post.metadata.author,
                            ),
                          });
                          await refresh();
                        })
                      }
                      onSaved={() => refresh()}
                    >
                      <Button
                        variant="ghost"
                        onClick={() =>
                          compose(post.id, readAudience(post.body)?.id)
                        }
                      >
                        <Icon name="reply" /> Reply
                      </Button>
                    </PostActions>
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
                    onClick={() => navigate("network")}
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
            {data && (
              <Circles
                author={data.author}
                circles={data.circles}
                refresh={refresh}
              />
            )}
            <Seeding />
            <details className="advanced-connection">
              <summary>
                Connect directly with a peer{" "}
                <span>Exchange a ticket without a tracker</span>
              </summary>
              <div className="advanced-connection-body">
                <h2>A direct line to your people.</h2>
                <p>
                  Exchange a peer ticket to sync public posts and their
                  attachments. Sharing follows your device’s seeding policy.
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
                  When seeding is active, anyone with your ticket can request
                  the public posts and media you hold.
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
              </div>
            </details>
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
