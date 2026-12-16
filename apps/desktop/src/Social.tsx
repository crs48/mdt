import { QuestionPost, type QuestionTools } from "./QuestionPost";
import { AiBadge } from "./AiBadge";
import { readAudience } from "./audience";
import { useEffect, useState, useRef, useMemo } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  Bookmark,
  BookmarkCheck,
  Heart,
  Repeat2,
  Quote,
  Link2,
} from "lucide-react";
import { Button } from "./components/ui";
import { relation, plain } from "./relations";
import { strip, readDisplay, visuals } from "./display";
import { Gallery, withoutGallery, type MediaMap } from "./Media";
import { PostContent } from "./PostContent";
import type { Attachment, Post } from "./types";

type Counts = {
  replies: number;
  likes: number;
  liked: boolean;
  reposts: number;
  reposted: boolean;
  bookmarks: number;
  bookmarked: boolean;
};
export type Kind = "like" | "repost" | "bookmark";
type Context = { posts: Post[]; media: MediaMap };
export function useConversation(
  feed: Post[] | undefined,
  peek: Post | undefined,
  error: (s: string) => void,
) {
  const [context, setContext] = useState<Context>({ posts: [], media: {} });
  const [session, setSession] = useState<Post[]>([]);
  const [counts, setCounts] = useState<Record<string, Counts>>({});
  const [share, setShare] = useState<Post>();
  const [busy, setBusy] = useState(false);
  const lock = useRef(false);
  const rows = useMemo(
    () =>
      Array.from(
        new Map(
          [...session, ...(feed ?? []), ...context.posts].map((p) => [p.id, p]),
        ).values(),
      ),
    [feed, context, session],
  );
  const index = useMemo(() => new Map(rows.map((p) => [p.id, p])), [rows]);
  useEffect(() => {
    if (!feed) return;
    let current = true;
    async function load() {
      const seen = new Set([...feed!, ...session].map((p) => p.id));
      const extra: Post[] = [];
      const media: MediaMap = {};
      async function fetchPosts(ids: string[], related = false) {
        const result = await invoke<Context>("conversation", { ids, related });
        if (!result.posts) return;
        for (const p of result.posts)
          if (!seen.has(p.id)) {
            seen.add(p.id);
            extra.push(p);
          }
        Object.assign(media, result.media);
      }
      if (peek) await fetchPosts([peek.id], true);
      const targets = new Set<string>();
      for (const p of [
        ...feed!,
        ...session,
        ...extra,
        ...(peek ? [peek] : []),
      ]) {
        const id = relation(p)?.id ?? p.metadata.reply_to;
        if (id && !seen.has(id)) targets.add(id);
      }
      const ids = [...targets];
      for (let i = 0; i < ids.length && current; i += 100)
        await fetchPosts(ids.slice(i, i + 100));
      if (current) setContext({ posts: extra, media });
    }
    load().catch((e) => {
      if (current) error(String(e));
    });
    return () => {
      current = false;
    };
  }, [feed, peek, session, error]);
  useEffect(() => {
    let current = true;
    async function load() {
      const next: Record<string, Counts> = {};
      const ids = rows.map((p) => p.id);
      for (let i = 0; i < ids.length && current; i += 100)
        Object.assign(
          next,
          await invoke("reactions", { ids: ids.slice(i, i + 100) }),
        );
      if (current) setCounts(next);
    }
    load().catch((e) => {
      if (current) error(String(e));
    });
    return () => {
      current = false;
    };
  }, [rows, error]);
  async function react(
    post: Post,
    kind: Kind,
    changed: (added: Post[], removed: Set<string>) => void,
  ) {
    if (lock.current || !counts[post.id]) return;
    const id = post.id;
    const enabled = !(kind === "like"
      ? counts[id]?.liked
      : kind === "bookmark"
        ? counts[id]?.bookmarked
        : counts[id]?.reposted);
    lock.current = true;
    setBusy(true);
    try {
      const events = await invoke<Post[]>("set_reaction", {
        id,
        kind,
        enabled,
      });
      const removed = new Set(
        events.flatMap((p) =>
          p.metadata.withdrawal ? [p.metadata.withdrawal.root] : [],
        ),
      );
      const added = events.filter((p) => !p.metadata.withdrawal);
      setSession((prev) => [
        ...added,
        ...prev.filter((p) => !removed.has(p.id)),
      ]);
      changed(added, removed);
      setShare(undefined);
      void invoke("peer_ticket").catch((e) =>
        error("Reaction saved locally. " + e),
      );
    } catch (e) {
      error(String(e));
    } finally {
      setBusy(false);
      lock.current = false;
    }
  }
  return {
    rows,
    index,
    counts,
    context,
    setSession,
    share,
    setShare,
    react,
    busy,
  };
}

export type Tools = {
  questionTools: QuestionTools;
  profile: (id: string, name: string) => void;
  groupName: (id: string) => string;
  counts: Record<string, Counts>;
  index: Map<string, Post>;
  open: (p: Post) => void;
  share: (p: Post) => void;
  talk?: (p: Post) => void;
  me?: string;
  like: (p: Post) => void;
  saved: string[];
  bookmark: (id: string) => void;
  busy: boolean;
  media: MediaMap;
  save: (id: string, a: Attachment) => void;
};
const compactNumber = new Intl.NumberFormat("en", {
  notation: "compact",
  maximumFractionDigits: 1,
});
export function countLabel(n?: number) {
  return n ? compactNumber.format(n) : null;
}
export function Reactions({ post, tools }: { post: Post; tools: Tools }) {
  const stats = tools.counts[post.id];
  const saved = tools.saved.includes(post.id);
  return (
    <>
      <Button
        variant="ghost"
        className="repost-action"
        aria-label="Repost or quote"
        data-tip="Repost, quote or bookmark publicly"
        aria-description={String(stats?.reposts ?? 0) + " reposts"}
        aria-pressed={!!stats?.reposted}
        disabled={tools.busy || !stats}
        onClick={() => tools.share(post)}
      >
        <Repeat2 />
        {countLabel(stats?.reposts)}
      </Button>
      <Button
        variant="ghost"
        className="like-action"
        aria-description={String(stats?.likes ?? 0) + " likes"}
        aria-label={stats?.liked ? "Unlike" : "Like publicly"}
        data-tip={stats?.liked ? "Unlike|L" : "Like publicly|L"}
        aria-pressed={!!stats?.liked}
        disabled={tools.busy || !stats}
        onClick={() => tools.like(post)}
      >
        <Heart fill={stats?.liked ? "currentColor" : "none"} />
        {countLabel(stats?.likes)}
      </Button>
      <Button
        variant="ghost"
        className="bookmark-action"
        aria-label="Bookmark"
        aria-pressed={saved}
        aria-description={
          String(stats?.bookmarks ?? 0) +
          " public bookmarks. This button only changes your private save."
        }
        data-tip={
          (saved ? "Remove private save" : "Save privately") +
          " · " +
          (stats?.bookmarks ?? 0) +
          " public bookmarks|B"
        }
        onClick={() => tools.bookmark(post.id)}
      >
        {saved ? <BookmarkCheck /> : <Bookmark />}
        <span data-public={!!stats?.bookmarked}>
          {countLabel(stats?.bookmarks)}
        </span>
      </Button>
    </>
  );
}
function content(post: Post) {
  const files = post.metadata.attachments;
  const body = withoutGallery(relation(post)?.text ?? post.body, files);
  const items = visuals(strip(body), files, readDisplay(body).cards);
  const linked = new Set(items.map((i) => i.url));
  return {
    id: post.id,
    body,
    files,
    first: items[0],
    count:
      items.length + files.filter((f) => !linked.has("media/" + f.hash)).length,
  };
}
type Content = ReturnType<typeof content>;
function RenderContent({
  value,
  tools,
  collapsed,
  full,
}: {
  value: Content;
  tools: Tools;
  collapsed: boolean;
  full: boolean;
}) {
  const { id, body, files, first } = value;
  const media = useMemo(
    () =>
      Object.fromEntries(
        files.map(({ hash }) => [hash, tools.media[id + "/" + hash]]),
      ),
    [files, tools.media, id],
  );
  const visible = collapsed
    ? first
      ? files.filter((f) => "media/" + f.hash === first.url)
      : files.slice(0, 1)
    : files;
  return (
    <>
      {(strip(body).trim() || readAudience(body)) && (
        <PostContent
          groupName={tools.groupName}
          body={body}
          attachments={files}
          media={media}
          full={full}
          collapsed={collapsed}
        />
      )}
      <Gallery
        files={visible}
        media={media}
        body={body}
        save={(file) => tools.save(id, file)}
      />
    </>
  );
}
export function QuotePreview({ post, tools }: { post: Post; tools: Tools }) {
  return (
    <Reference
      link={{ kind: "quote", id: post.id, text: "" }}
      tools={tools}
      value={content(post)}
      preview={post}
    />
  );
}
function Reference({
  link: ref,
  preview,
  tools,
  limit,
  value,
}: {
  link: ReturnType<typeof relation>;
  preview?: Post;
  tools: Tools;
  limit?: number;
  value?: Content;
}) {
  if (!ref) return null;
  const target = preview ?? tools.index.get(ref.id);
  const valid =
    target &&
    (ref.kind !== "like" ||
      (target.metadata.author === ref.author &&
        (target.metadata.revision?.root ?? target.id) === ref.root));
  return (
    <div className={"reference " + ref.kind}>
      <button
        className="reference-heading"
        disabled={!valid || !!preview}
        onClick={() => target && tools.open(target)}
      >
        {ref.kind === "bookmark" ? (
          <Bookmark size={14} />
        ) : ref.kind === "like" ? (
          <Heart size={14} />
        ) : ref.kind === "quote" ? (
          <Quote size={14} />
        ) : (
          <Repeat2 size={14} />
        )}
        {ref.kind === "bookmark"
          ? "Bookmarked publicly"
          : ref.kind === "like"
            ? "Liked"
            : ref.kind === "quote"
              ? "Quoted"
              : "Reposted"}{" "}
        <strong>{valid ? target?.metadata.name : "Post unavailable"}</strong>
        {valid && (
          <AiBadge
            ai={target?.metadata.ai}
            feedback={target?.metadata.feedback}
          />
        )}
        {valid && !preview && <span>View thread ↗</span>}
      </button>
      {valid && target && (
        <>
          {ref.kind === "bookmark" ||
          ref.kind === "like" ||
          limit === 0 ||
          !value ||
          (!value.count && !readDisplay(value.body).layout) ? (
            <button
              className="reference-text"
              disabled={!!preview}
              onClick={() => tools.open(target)}
            >
              {plain(target).slice(0, 420)}
            </button>
          ) : (
            <RenderContent
              key={target.id}
              value={value}
              tools={tools}
              collapsed={limit === 1}
              full={limit === undefined}
            />
          )}
        </>
      )}
    </div>
  );
}
export function RichPost({
  post,
  tools,
  full = false,
}: {
  post: Post;
  tools: Tools;
  full?: boolean;
}) {
  const [expanded, setExpanded] = useState(false);
  const own = useMemo(() => content(post), [post]);
  const ref = relation(post);
  const target =
    ref && ref.kind !== "like" ? tools.index.get(ref.id) : undefined;
  const quoted = useMemo(
    () => (target ? content(target) : undefined),
    [target],
  );
  const count = own.count;
  const multiple = count + (quoted?.count ?? 0) > 1;
  const collapsed = multiple && !full && !expanded;
  return (
    <QuestionPost post={post} questions={tools.questionTools} full={full}>
      <RenderContent
        key={post.id}
        tools={tools}
        value={own}
        full={full || expanded}
        collapsed={collapsed}
      />
      <Reference
        link={ref}
        tools={tools}
        value={quoted}
        limit={collapsed ? (count ? 0 : 1) : undefined}
      />
      {!full && multiple && (
        <Button
          variant="ghost"
          aria-expanded={expanded}
          onClick={() => setExpanded(!expanded)}
        >
          {expanded ? "Show less" : "Show more"}
        </Button>
      )}
    </QuestionPost>
  );
}
export function ShareOptions({
  post,
  reposted,
  bookmarked,
  publicSave,
  toggle,
  quote,
  disabled,
}: {
  post: Post;
  reposted: boolean;
  bookmarked: boolean;
  publicSave: () => void;
  toggle: () => void;
  quote: () => void;
  disabled: boolean;
}) {
  const [copied, setCopied] = useState("");
  const link = "mdt://post/" + post.id;
  return (
    <div className="share-options">
      <strong>{post.metadata.name}</strong>
      <p>{plain(post).slice(0, 210)}</p>
      <Button disabled={disabled} onClick={toggle} variant="ghost">
        <Repeat2 />
        {reposted ? "Undo repost" : "Repost publicly"}
      </Button>
      <Button disabled={disabled} onClick={publicSave} variant="ghost">
        <Bookmark />{" "}
        {bookmarked ? "Withdraw public bookmark" : "Bookmark publicly"}
      </Button>
      <p>
        Public bookmarks are signed and visible to others. Private saves stay on
        this device.
      </p>
      <Button
        disabled={disabled}
        onClick={quote}
        data-tip="Quote post|Q"
        variant="ghost"
      >
        <Quote />
        Quote post
      </Button>
      <Button
        variant="ghost"
        onClick={async () => {
          try {
            await navigator.clipboard.writeText(link);
            setCopied("Copied");
          } catch {
            setCopied(link);
          }
        }}
      >
        <Link2 />
        {copied || "Copy MDT link"}
      </Button>
    </div>
  );
}

export function Activity({ open }: { open: (p: Post) => void }) {
  const [items, setItems] = useState<Post[]>();
  const [problem, setProblem] = useState("");
  useEffect(() => {
    let active = true;
    invoke<Post[]>("activity")
      .then((events) => {
        if (!active) return;
        const unique = new Set<string>();
        setItems(
          events.filter((event) => {
            const ref = relation(event);
            if (!ref) return !!event.metadata.reply_to;
            if (ref.kind === "quote") return true;
            const key = [event.metadata.author, ref.kind, ref.id].join(":");
            if (unique.has(key)) return false;
            unique.add(key);
            return true;
          }),
        );
      })
      .catch((e) => {
        if (active) setProblem(String(e));
      });
    return () => {
      active = false;
    };
  }, []);
  return (
    <div className="activity-list">
      <p>
        {problem ||
          (!items
            ? "Finding activity…"
            : items.length
              ? "Recent public activity on your posts"
              : "No replies, quotes, reposts, bookmarks or likes yet.")}
      </p>
      {items?.map((event) => {
        const ref = relation(event);
        const label = ref
          ? {
              bookmark: "bookmarked publicly",
              like: "liked",
              repost: "reposted",
              quote: "quoted",
            }[ref.kind]
          : "replied to";
        return (
          <button key={event.id} onClick={() => open(event)}>
            <strong>{event.metadata.name}</strong> {label} your post
            <small>
              {event.metadata.author.slice(0, 10)}… ·{" "}
              {new Date(event.metadata.created_at * 1000).toLocaleString()}
            </small>
            {(!ref || ref.kind === "quote") && (
              <span>{plain(event).slice(0, 165)}</span>
            )}
          </button>
        );
      })}
    </div>
  );
}
