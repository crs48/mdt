import { AiBadge } from "./AiBadge";
import { useLayoutEffect, useRef, type ReactNode } from "react";
import { motion, useReducedMotion } from "motion/react";
import { ArrowLeft, Reply, Sparkles, X, MessagesSquare } from "lucide-react";

import { Button } from "./components/ui";
import { Reactions, RichPost, type Tools } from "./Social";
import { plain, relation } from "./relations";
import type { Post } from "./types";

export const shortcuts = [
  ["New post", "C"],
  ["Search loaded posts", "/"],
  ["Next / previous post", "J  K"],
  ["Peek at conversation", "Space"],
  ["Reply", "R"],
  ["Like publicly", "L"],
  ["Quote post", "Q"],
  ["Bookmark", "B"],
  ["Toggle density", "D"],
  ["Reading pane (wide windows)", "V"],
  ["Quick actions", "⌘ / Ctrl K"],
  ["Publish", "⌘ / Ctrl Enter"],
  ["Close", "Esc"],
  ["Keyboard shortcuts", "?"],
];

export function Sheet({
  back,
  actionSlot,
  title,
  close,
  children,
}: {
  back?: () => void;
  actionSlot?: ReactNode;
  title: string;
  close: () => void;
  children: ReactNode;
}) {
  const reduce = useReducedMotion();
  const ref = useRef<HTMLDialogElement>(null);
  useLayoutEffect(() => {
    const el = ref.current!;
    el.showModal();
    (
      el.querySelector<HTMLElement>("textarea,.ProseMirror,.directory-query") ??
      el
    ).focus({
      preventScroll: true,
    });
    return () => el.close();
  }, []);
  return (
    <motion.dialog
      initial={reduce ? false : { opacity: 0, y: 9, scale: 0.986 }}
      animate={{ opacity: 1, y: 0, scale: 1 }}
      transition={{ duration: 0.18, ease: [0.2, 0.86, 0.28, 1] }}
      exit={{
        opacity: 0,
        y: reduce ? 0 : 4,
        transition: { duration: reduce ? 0 : 0.11 },
      }}
      ref={ref}
      className="sheet"
      aria-label={title}
      onKeyDownCapture={(e) => {
        // BlockNote consumes Escape to blur. WebKit can also make the next
        // dialog cancel event non-cancelable after dismissing a reply. Handle
        // Escape in both editors so returning to the thread keeps it open.
        if (
          e.key !== "Escape" ||
          e.nativeEvent.isComposing ||
          !(
            e.target instanceof HTMLElement &&
            e.target.closest("dialog") === e.currentTarget &&
            e.target.closest(".bn-editor, .composer textarea")
          ) ||
          document.querySelector(
            ".bn-suggestion-menu,.bn-suggestion-decorator,[role=menu]",
          )
        )
          return;
        e.preventDefault();
        e.stopPropagation();
        close();
      }}
      onCancel={(e) => {
        if (e.target !== e.currentTarget) return;
        e.preventDefault();
        close();
      }}
      onClick={(e) => {
        if (e.target === ref.current) close();
      }}
    >
      <div>
        <div className="sheet-head">
          {back && (
            <Button
              variant="ghost"
              aria-label="Back to previous post"
              onClick={back}
            >
              <ArrowLeft size={16} />
            </Button>
          )}
          <strong style={{ marginRight: "auto" }}>{title}</strong>
          {actionSlot}
          <Button
            variant="ghost"
            aria-label="Close"
            data-tip="Close|Esc"
            onClick={close}
          >
            <X size={16} />
          </Button>
        </div>
        {children}
      </div>
    </motion.dialog>
  );
}

export function Conversation({
  tools,
  phrase,
  post,
  posts,
  reply,
  replyWithAI,
  draft,
  open,
}: {
  tools: Tools;
  phrase: string;
  post: Post;
  posts: Post[];
  draft?: { target: Post; editor: ReactNode };
  reply: (id: string) => void;
  replyWithAI: (post: Post) => void;
  open: (p: Post) => void;
}) {
  const root = post;
  const ancestors: Post[] = [];
  const seen = new Set([root.id]);
  let first = root;
  while (first.metadata.reply_to) {
    const previous = tools.index.get(first.metadata.reply_to);
    if (!previous || seen.has(previous.id)) break;
    seen.add(previous.id);
    ancestors.unshift(previous);
    first = previous;
  }
  const children = new Map<string, Post[]>();
  for (const item of posts) {
    const id = item.metadata.reply_to;
    if (!id) continue;
    if (!children.has(id)) children.set(id, []);
    children.get(id)!.push(item);
  }
  if (
    draft &&
    !tools.index.has(draft.target.id) &&
    draft.target.id !== root.id &&
    !seen.has(draft.target.id)
  ) {
    const key = draft.target.metadata.reply_to ?? root.id;
    children.set(key, [draft.target, ...(children.get(key) ?? [])]);
  }
  const replies = children.get(root.id) ?? [];
  const messages = [...ancestors, root];
  const depths = new Map<string, number>();
  // Traverse oldest-first and indent branches without indenting a linear thread.
  const pending = [...replies];
  while (pending.length) {
    const item = pending.pop()!;
    if (seen.has(item.id)) continue;
    seen.add(item.id);
    messages.push(item);
    const parent = item.metadata.reply_to!;
    depths.set(
      item.id,
      (depths.get(parent) ?? 0) +
        ((children.get(parent)?.length ?? 0) > 1 ? 1 : 0),
    );
    pending.push(...(children.get(item.id) ?? []));
  }
  if (draft && !seen.has(draft.target.id)) messages.push(draft.target);
  const chain = messages.every(
    (p) => p.metadata.author === root.metadata.author,
  )
    ? messages
    : [];
  const signers = new Map<string, Post>();
  for (const record of posts) {
    const link = relation(record);
    if (link?.id !== post.id || link.kind === "quote") continue;
    if (
      link.kind === "like" &&
      (link.author !== post.metadata.author ||
        link.root !== (post.metadata.revision?.root ?? post.id))
    )
      continue;
    signers.set(link.kind + record.metadata.author, record);
  }
  const ref = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const el = ref.current?.closest("dialog");
    if (el) {
      el.scrollTop = 0;
      (
        el.querySelector<HTMLElement>(
          "textarea,.ProseMirror,.directory-query",
        ) ?? el
      ).focus({
        preventScroll: true,
      });
    }
  }, []);
  useLayoutEffect(() => {
    const container = ref.current;
    if (!container || !phrase) return;
    // Wait for the lazy Markdown mount and match rendered text, including inline emphasis.
    function reveal() {
      const article =
        container?.querySelector(
          ".message[aria-current=true] .markdown, .message:only-of-type .markdown",
        ) ?? container?.querySelector(".message .markdown");
      if (!article) return;
      const walker = document.createTreeWalker(article, NodeFilter.SHOW_TEXT);
      let body = "";
      const nodes: Node[] = [];
      while (walker.nextNode()) {
        nodes.push(walker.currentNode);
        body += walker.currentNode.textContent;
      }
      const start = body.toLowerCase().indexOf(phrase);
      if (start < 0) return;
      const range = new Range();
      let offset = 0;
      for (const node of nodes) {
        const end = offset + (node.textContent?.length ?? 0);
        if (offset <= start && start < end)
          range.setStart(node, start - offset);
        if (start + phrase.length <= end) {
          range.setEnd(node, start + phrase.length - offset);
          break;
        }
        offset = end;
      }
      if (typeof Highlight !== "undefined" && CSS.highlights)
        CSS.highlights.set("match", new Highlight(range));
      const dialog = container?.closest("dialog");
      if (dialog)
        dialog.scrollTop +=
          range.getBoundingClientRect().top -
          dialog.getBoundingClientRect().top -
          dialog.clientHeight * 0.42;
    }
    const observer = new MutationObserver(reveal);
    observer.observe(container, { childList: true, subtree: true });
    const frame = requestAnimationFrame(reveal);
    return () => {
      cancelAnimationFrame(frame);
      observer.disconnect();
      CSS.highlights?.delete("match");
    };
  }, [phrase]);
  return (
    <div ref={ref} className="conversation">
      {first.metadata.reply_to && (
        <div className="context-line">Parent post isn’t loaded</div>
      )}
      {messages.map((p, i) => {
        return (
          <div
            key={p.id}
            className="message"
            style={{
              marginInlineStart: Math.min(3, depths.get(p.id) ?? 0) * 12,
            }}
            data-reply-target={draft?.target.id === p.id || undefined}
            aria-current={
              p.id === (draft?.target.id ?? root.id) &&
              (messages.length > 1 || post.metadata.reply_to)
                ? "true"
                : undefined
            }
          >
            <Seal id={p.metadata.author} />
            <div>
              <button
                className="byline"
                data-tip="View profile"
                disabled={!!draft}
                onClick={() =>
                  tools.profile(p.metadata.author, p.metadata.name)
                }
              >
                <strong>{p.metadata.name}</strong>
              </button>
              <AiBadge ai={p.metadata.ai} feedback={p.metadata.feedback} />
              <time>{timeLabel(p.metadata.created_at)}</time>
              {chain.length > 1 && i < chain.length && (
                <small>
                  {i + 1} / {chain.length}
                </small>
              )}
              {p.metadata.source && (
                <small>
                  {" "}
                  · Imported from {p.metadata.source.platform} (attribution by
                  importer)
                </small>
              )}
              <RichPost post={p} tools={tools} full />
              <div className="thread-actions">
                <Button
                  variant="ghost"
                  className="inline-reply"
                  disabled={!!draft}
                  onClick={() => reply(p.id)}
                >
                  <Reply />
                  Reply{p === post && <kbd>R</kbd>}
                </Button>
                <Button
                  variant="ghost"
                  aria-label={"Reply with Vibe to " + p.metadata.name}
                  data-tip="Reply with Vibe"
                  disabled={!!draft}
                  onClick={() => replyWithAI(p)}
                >
                  <Sparkles />
                </Button>
                {tools.talk &&
                  tools.me !== p.metadata.author &&
                  !p.metadata.source && (
                    <Button
                      variant="ghost"
                      aria-label="Want to talk about this?"
                      data-tip="Want to talk about this?"
                      disabled={!!draft}
                      onClick={() => tools.talk?.(p)}
                    >
                      <MessagesSquare />
                    </Button>
                  )}
                <Reactions post={p} tools={tools} />
              </div>
            </div>
            {draft?.target.id === p.id && draft.editor}
          </div>
        );
      })}
      {posts
        .filter(
          (p) => relation(p)?.kind === "quote" && relation(p)?.id === post.id,
        )
        .map((p) => (
          <button key={p.id} className="context-line" onClick={() => open(p)}>
            <strong>{p.metadata.name} quoted</strong>
            <span>{plain(p)}</span>
          </button>
        ))}
      {!!signers.size && (
        <div className="person-records">
          {[...signers.values()].map((p) => (
            <button
              key={p.id}
              data-tip={p.metadata.author}
              onClick={() => open(p)}
            >
              {p.metadata.name}{" "}
              {relation(p)?.kind === "bookmark"
                ? "bookmarked publicly"
                : relation(p)?.kind === "like"
                  ? "liked"
                  : "reposted"}
            </button>
          ))}
        </div>
      )}
      <div className="thread-tail">
        {replies.length} {replies.length === 1 ? "reply" : "replies"} loaded{" "}
        <span>
          Previous <kbd>K</kbd> Next <kbd>J</kbd>
        </span>
      </div>
    </div>
  );
}

export function timeLabel(seconds: number) {
  const minutes = Math.floor((Date.now() / 1000 - seconds) / 60);
  if (minutes >= 0 && minutes < 1440)
    return minutes < 1
      ? "Just now"
      : minutes < 60
        ? minutes + "m ago"
        : Math.floor(minutes / 60) + "h ago";
  const date = new Date(seconds * 1000);
  return date.toLocaleDateString(undefined, {
    month: "short",
    day: "numeric",
    year:
      date.getFullYear() === new Date().getFullYear() ? undefined : "numeric",
  });
}
export function Excerpt({ body, term }: { body: string; term: string }) {
  const match = body.toLowerCase().indexOf(term);
  const start = Math.max(0, match - 78),
    end = Math.max(200, match + term.length + 92);
  if (!term)
    return (
      <div className="excerpt">
        {body.replace(/^# +/, "").replace(/\*\*/g, "").slice(0, 260)}
      </div>
    );
  return (
    <div className="excerpt">
      {start > 0 ? "…" : ""}
      {match < 0 ? (
        body.slice(0, end)
      ) : (
        <>
          {body.slice(start, match)}
          <mark>{body.slice(match, match + term.length)}</mark>
          {body.slice(match + term.length, end)}
        </>
      )}
      {end < body.length ? "…" : ""}
    </div>
  );
}

// A stable visual fingerprint, even when two signing keys share a display name.
export function Seal({ id }: { id: string }) {
  let hash = 2166136261;
  for (const c of id) hash = Math.imul(hash ^ c.charCodeAt(0), 16777619) >>> 0;
  const [bg, fg] = [
    ["#53417b", "#d4bcff"],
    ["#783e30", "#ffbe8e"],
    ["#244e54", "#84e8c7"],
    ["#2e487b", "#a7caff"],
    ["#743a5a", "#ffadd1"],
    ["#5c552f", "#f7db82"],
    ["#3e5932", "#caf693"],
  ][hash % 7];
  const count = 5 + ((hash >> 4) & 3),
    phase = hash % 45;
  return (
    <svg
      aria-hidden
      className="avatar seal"
      viewBox="-16 -16 32 32"
      style={{ background: bg, color: fg }}
    >
      {Array.from({ length: count }, (_, i) => (
        <g key={i} transform={`rotate(${phase + (i * 360) / count})`}>
          {
            [
              <ellipse cx="0" cy="-6" rx="3" ry="6.5" fill="currentColor" />,
              <path
                d="M0 0Q-9-7 0-13Q8-6 0 0Z"
                stroke="currentColor"
                fill="none"
                strokeWidth="1.5"
              />,
              <path d="M0-13L4-5L0-2L-3-8Z" fill="currentColor" />,
              <circle cy="-8" r="3.5" fill="currentColor" />,
            ][(hash >> 8) & 3]
          }
        </g>
      ))}
      <circle r="2.6" fill={bg} />
    </svg>
  );
}
