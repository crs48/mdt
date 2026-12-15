import {
  Plus,
  RefreshCw,
  Search,
  ChevronLeft,
  X,
  Check,
  MessageCircle,
  ChartNoAxesColumn,
  AlignLeft,
  ArrowLeftRight,
  Star,
  ArrowUpRight,
  Pencil,
  ChevronRight,
  Globe2,
} from "lucide-react";
import { invoke } from "@tauri-apps/api/core";
import {
  useState,
  useLayoutEffect,
  useEffect,
  useRef,
  createContext,
  useContext,
} from "react";

import type { Post } from "./types";
import { PostContent } from "./PostContent";
import { promptProse, questionContent } from "./questionMarker";
export { questionLink, questionContent } from "./questionMarker";
import "./questions.css";

import {
  useQuestionPage,
  filters,
  type Answer,
  type Question,
  type Pages,
  type Section,
  type Filter,
  type Comparison,
} from "./questionPages";
import { PollResults, shareOf } from "./PollResults";

export type Destination = {
  id?: string;
  person?: string;
  ask?: boolean;
  parent?: Post;
  choice?: string;
  mode?: "single" | "multiple" | "text";
  queue?: boolean;
  section?: Section;
  report?: Post;
};
type Location = Destination & { compare?: boolean; filter?: Filter };
function PageEnd({ pages, noun }: { pages: Pages; noun: string }) {
  if (pages.error)
    return (
      <div role="alert">
        {pages.error}
        <button onClick={pages.retry}>Retry</button>
      </div>
    );
  if (!pages.data)
    return pages.pending ? (
      <p role="status" className="q-loading">
        Loading {noun}…
      </p>
    ) : null;
  if (!pages.data.next) return null;
  return (
    <button className="q-more" disabled={pages.pending} onClick={pages.more}>
      {pages.pending ? "Loading…" : "More " + noun}
    </button>
  );
}
const replies = (n: number) => n + " " + (n === 1 ? "answer" : "answers");
const content = questionContent;
const title = (q: Question) =>
  content(q.post).split("\n")[0].replace(/^# /, "");
// A custom signed prompt may include context beyond the generated list of choices.
const description = (q: Question) =>
  promptProse(q.post, q.prompt.options).split("\n").slice(1).join("\n").trim();
const explanation = (p: Post) =>
  content(p).replace(/^\*\*My answer: .*?\*\*(?:\n\n|$)/, "");
const encode = (kind: string, value: object, text: string) =>
  "<!--mdt-" +
  kind +
  ":" +
  JSON.stringify({ v: 1, ...value }).replace(
    /[<>-]/g,
    (c) => "\\u" + c.charCodeAt(0).toString(16).padStart(4, "0"),
  ) +
  "-->\n\n" +
  text;
const answer = (q: Question, id: string) =>
  q.answers.find((a) => a.selection && a.post.metadata.author === id);
const request = (request: object) => invoke("network_request", { request });
const root = (p: Post) => p.metadata.revision?.root ?? p.id;

// Session-only drafts survive closing the window without writing personal answers to disk.
const drafts = new Map<string, unknown>();
const DraftOwner = createContext("");
function useDraft<T>(
  field: string,
  initial: T,
  prepare: (v: T) => T = (v) => v,
): [T, (v: T) => void] {
  const key = useContext(DraftOwner) + ":" + field;
  const [value, set] = useState(() =>
    prepare(drafts.has(key) ? (drafts.get(key) as T) : initial),
  );
  return [
    value,
    (v) => {
      drafts.set(key, v);
      set(v);
    },
  ];
}
export function Questions({
  initial,
  known = [],
  me,
  close,
  thread,
  refresh,
}: {
  initial: Destination;
  known?: readonly (readonly [string, string])[];
  me: string;
  close: () => void;
  thread: (p: Post) => void;
  refresh: () => Promise<unknown>;
}) {
  function dismiss() {
    const el = dialog.current;
    if (!el || matchMedia("(prefers-reduced-motion: reduce)").matches)
      return close();
    if (el.dataset.closing) return;
    el.dataset.closing = "true";
    el.animate(
      [
        { opacity: 1, transform: "none" },
        { opacity: 0, transform: "translateY(4px) scale(.992)" },
      ],
      { duration: 110, easing: "ease-in", fill: "forwards" },
    ).onfinish = close;
  }
  const dialog = useRef<HTMLDialogElement>(null);
  const [saved, ack] = useState("");
  useEffect(() => {
    if (saved) {
      const timer = setTimeout(() => ack(""), 1800);
      return () => clearTimeout(timer);
    }
  }, [saved]);
  const [version, reload] = useState(0);
  const [error, fail] = useState(""),
    [busy, lock] = useState(false);
  const [path, route] = useState<Location[]>(
    initial.id || initial.person || initial.ask || initial.queue
      ? [{}, initial]
      : [initial],
  );
  const page = path.at(-1)!,
    person = page.person,
    section = page.section ?? "answered",
    filter = page.filter ?? "All";
  const [search, query] = useState("");
  const [skipped, skip] = useState<string[]>([]);
  const [first, pin] = useState("");
  const [completed, advance] = useState(0);
  const [jump, searchEnter] = useState<string>();
  const focusQuestion = useRef(false);
  const queue = !!page.queue;
  const browse = useQuestionPage(
    { scope: queue ? "unanswered" : "all", search: search.trim() || undefined },
    version,
    me,
  );
  const list = (browse.data?.items ?? []).filter(
    (v) => !queue || !skipped.includes(v.post.id),
  );
  const selected =
    page.id ??
    list.find((v) => v.post.id === first)?.post.id ??
    list[0]?.post.id;
  const detail = useQuestionPage(
    selected && !person && !page.ask && !queue
      ? { scope: "detail", id: selected }
      : null,
    version,
    me,
  );
  const history = useQuestionPage(
    person
      ? page.compare
        ? { scope: "compare", person, filter: filters[filter] }
        : { scope: section, person }
      : null,
    version,
    me,
  );
  const q = queue
    ? list.find((v) => v.post.id === selected)
    : detail.data?.items[0];
  const seed = useRef(initial.choice);
  useEffect(() => {
    if (q) seed.current = undefined;
  }, [q]);
  const items = history.data?.items ?? [];
  const replace = (fields: Location) =>
    route([...path.slice(0, -1), { ...page, ...fields }]);
  const choose = (filter: Filter) => replace({ filter });
  const select = (id: string) => (queue ? pin(id) : go({ id }));
  const loading = page.ask
    ? false
    : person
      ? history.pending
      : queue
        ? browse.pending
        : detail.pending;
  const savedButUpdating = (queue ? browse : detail).refreshing;
  const people = new Map([
    ...known,
    ...[...list, ...items, ...(q ? [q] : [])]
      .flatMap((v) => [v.post, ...v.answers.map((a) => a.post)])
      .map((p) => [p.metadata.author, p.metadata.name] as const),
  ]);
  // Skip ahead without publishing or marking anything as answered.
  useEffect(() => {
    if (
      queue &&
      !list.length &&
      browse.data?.next &&
      !browse.pending &&
      !browse.error
    )
      browse.more();
  }, [queue, list.length, browse.data?.next, browse.pending, browse.error]);
  const positions = useRef(
    new WeakMap<typeof page, { top: number; index: number }>(),
  );
  const go = (next: typeof page) => {
    const pane = dialog.current?.querySelector("fieldset");
    if (pane)
      positions.current.set(page, {
        top: pane.scrollTop,
        index: Array.from(pane.querySelectorAll("button")).indexOf(
          document.activeElement as HTMLButtonElement,
        ),
      });
    if (next.queue) {
      pin("");
      skip([]);
      advance(0);
    }
    route([...path.slice(-39), next]);
    fail("");
  };
  useEffect(() => {
    const d = dialog.current!;
    d.showModal();
    if (initial.ask) d.querySelector<HTMLInputElement>(".q-ask input")?.focus();
    else d.focus();
    return () => {
      d.close();
    };
  }, []);
  useLayoutEffect(() => {
    const pane = dialog.current!.querySelector("fieldset")!;
    const previous = positions.current.get(page);
    if (previous && loading) return;
    pane.scrollTop = previous?.top ?? 0;
    if (previous && previous.index >= 0)
      pane
        .querySelectorAll("button")
        [previous.index]?.focus({ preventScroll: true });
    if (!dialog.current!.contains(document.activeElement))
      pane.focus({ preventScroll: true });
    positions.current.delete(page);
  }, [
    page,
    !!(positions.current.get(page) && loading),
    queue ? q?.post.id : null,
  ]);
  // Enter also works before the debounced local search has returned.
  useEffect(() => {
    if (jump === undefined || browse.pending) return;
    searchEnter(undefined);
    if (jump === search && list[0]) {
      focusQuestion.current = true;
      select(list[0].post.id);
    }
  }, [jump, search, browse.pending]);
  useLayoutEffect(() => {
    if (!focusQuestion.current || !q) return;
    focusQuestion.current = false;
    dialog.current
      ?.querySelector<HTMLElement>(
        "fieldset input:not(:disabled),fieldset textarea,fieldset .q-edit",
      )
      ?.focus();
  }, [q, page]);
  const retryAction = useRef<(() => void) | null>(null);
  const retry = useRef({ input: "", key: "" });
  async function save(
    body: string,
    parent: string | null,
    parents: string[] = [],
  ) {
    const input = JSON.stringify([body, parent, parents]);
    if (retry.current.input !== input)
      retry.current = { input, key: crypto.randomUUID() };
    const key = retry.current.key;
    if (parents.length) {
      await request({
        method: "revise",
        parents,
        body,
        keep_media: true,
        attachments: [],
        idempotency_key: key,
      });
      return;
    }
    const post = await invoke<Post>("publish_question_post", {
      body,
      parent,
      idempotencyKey: key,
    });
    return post;
  }
  async function run(work: () => Promise<Post | void>, withdrawal = false) {
    if (busy) return;
    retryAction.current = null;
    const previous = document.activeElement as HTMLElement;
    lock(true);
    fail("");
    try {
      const created = await work();
      reload((v) => v + 1);
      ack(
        page.ask
          ? "Question published"
          : withdrawal
            ? "Answer withdrawn"
            : "Answer saved",
      );
      retry.current = { input: "", key: "" };
      if (queue) advance((n) => n + 1);
      if (!person && !page.ask && q) pin(queue ? "" : q.post.id);
      if (page.ask) {
        for (const k of ["labels", "question", "mode", "description"])
          drafts.delete(me + ":" + (page.parent?.id ?? "new") + ":" + k);
      } else if (q)
        for (const k of drafts.keys())
          if (k.startsWith(me + ":" + q.post.id + ":")) drafts.delete(k);
      if (created && page.ask)
        route([...path.slice(0, -1), { id: created.id }]);
      void refresh().catch(() =>
        fail("Saved. Refresh Home to see the updated feed."),
      );
      requestAnimationFrame(() =>
        dialog.current
          ?.querySelector<HTMLElement>("fieldset")
          ?.focus({ preventScroll: true }),
      );
    } catch (e) {
      retryAction.current = () => void run(work, withdrawal);
      fail("Couldn’t confirm the save. " + String(e));
      requestAnimationFrame(() => {
        if (previous.isConnected) previous.focus({ preventScroll: true });
      });
    } finally {
      lock(false);
    }
  }
  const target = person ?? (!page.ask ? q?.post.metadata.author : undefined);
  const identities = [...new Set([me, ...people.keys()])];
  const [expanded, expand] = useState(false);
  const labels = new Map<string, number>();
  for (const [id, label] of people)
    if (id !== me) labels.set(label, (labels.get(label) ?? 0) + 1);
  const name = (id: string) => {
    if (id === me) return "You";
    const label = people.get(id);
    if (!label) return id.slice(0, 10);
    return label === "You" || (labels.get(label) ?? 0) > 1
      ? label + " · " + id.slice(0, 6)
      : label;
  };
  const profile = (id: string) => (
    <button className="q-link" onClick={() => go({ person: id })}>
      <Avatar name={name(id)} identity={id === me ? undefined : id} />
      {name(id)}
    </button>
  );
  const card = (v: Question, a?: Answer) => (
    <button
      className="q-feature"
      key={v.post.id}
      onClick={() => go({ id: v.post.id })}
    >
      <div>
        <small>{title(v)}</small>
        {a ? <Response q={v} a={a} /> : <strong>{replies(v.total)}</strong>}
      </div>
      <ChevronRight size={16} />
    </button>
  );
  return (
    <DraftOwner.Provider value={me}>
      <dialog
        className="questions"
        data-subpage={!!(page.id || page.ask || person || queue)}
        ref={dialog}
        aria-label="Questions"
        onCancel={(e) => {
          e.preventDefault();
          if (!busy) dismiss();
        }}
        onKeyDown={(e) => {
          e.stopPropagation();
          if (busy || e.nativeEvent.isComposing) return;
          const el = e.target as HTMLElement;
          if (e.key === "Escape" && !el.closest(".q-search")) {
            const cancel =
              dialog.current?.querySelector<HTMLButtonElement>(".q-cancel");
            if (cancel) {
              e.preventDefault();
              cancel.click();
              return;
            }
            if (
              page === initial &&
              (initial.id || initial.ask || initial.person || initial.queue)
            ) {
              e.preventDefault();
              dismiss();
              return;
            }
            if (path.length > 1) {
              e.preventDefault();
              dialog.current
                ?.querySelector<HTMLButtonElement>("header button")
                ?.click();
              return;
            }
          }
          if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
            e.preventDefault();
            if (!e.repeat)
              el.closest(".q-ballot,.q-ask")
                ?.querySelector<HTMLButtonElement>("button.q-primary")
                ?.click();
            return;
          }
          if (
            el.closest("textarea,input:not([type=radio]):not([type=checkbox])")
          ) {
            if (e.key === "Escape" && el.closest(".q-search") && search) {
              e.preventDefault();
              query("");
            }
            if (e.key === "Enter" && el.closest(".q-search")) {
              e.preventDefault();
              searchEnter(search);
            }
            return;
          }
          if (e.metaKey || e.ctrlKey || e.altKey) return;
          if (
            e.key === "c" &&
            !e.repeat &&
            target &&
            target !== me &&
            !page.compare
          ) {
            e.preventDefault();
            go({ person: target, compare: true });
            return;
          }
          if (queue && e.key === "s" && !e.repeat) {
            e.preventDefault();
            dialog.current
              ?.querySelector<HTMLButtonElement>(".q-skip")
              ?.click();
            return;
          }
          if (page.compare && /^[1-5]$/.test(e.key)) {
            e.preventDefault();
            dialog.current
              ?.querySelectorAll<HTMLButtonElement>(".q-tabs button")
              [Number(e.key) - 1]?.click();
            return;
          }
          if (e.key === "/") {
            e.preventDefault();
            dialog.current
              ?.querySelector<HTMLInputElement>(".q-search input")
              ?.select();
          }
          if (e.key === "j" || e.key === "k") {
            e.preventDefault();
            const next = Math.min(
              list.length - 1,
              Math.max(
                0,
                list.findIndex((v) => v.post.id === q?.post.id) +
                  (e.key === "j" ? 1 : -1),
              ),
            );
            if (list[next]) {
              select(list[next].post.id);
              dialog.current
                ?.querySelectorAll<HTMLButtonElement>(".q-list button")
                [next]?.focus();
            }
          }
        }}
      >
        <header>
          <button
            aria-label="Back"
            disabled={busy || path.length === 1}
            onClick={() => {
              route(path.slice(0, -1));
              fail("");
            }}
          >
            <ChevronLeft size={19} />
          </button>
          Questions <span>/</span>{" "}
          <em>
            {page.ask
              ? "New question"
              : page.compare
                ? "Compare"
                : person
                  ? "Profile"
                  : queue
                    ? "To answer"
                    : "Browse"}
          </em>
          <span role="status" className="q-status">
            {saved && (
              <>
                <Check size={14} />
                {saved}
              </>
            )}
          </span>
          {!page.ask && (
            <button
              className="q-refresh"
              title="Refresh from this device"
              aria-label="Refresh from this device"
              disabled={busy || loading}
              onClick={() => reload((v) => v + 1)}
            >
              <RefreshCw size={15} />
            </button>
          )}
          <button
            aria-label="Close questions"
            disabled={busy}
            onClick={dismiss}
          >
            <X size={18} />
          </button>
        </header>
        {error && (
          <div className="q-error" role="alert">
            <span>{error}</span>
            {retryAction.current && (
              <button onClick={() => retryAction.current?.()}>Retry</button>
            )}
            <button onClick={() => fail("")} aria-label="Dismiss error">
              <X size={15} />
            </button>
          </div>
        )}
        <div className="q-layout">
          <div className="q-rail">
            <button
              className="q-primary"
              disabled={busy}
              onClick={() => go({ ask: true })}
            >
              <Plus size={16} />
              Ask a question
            </button>
            <nav aria-label="Question list" className="q-switch">
              <button
                disabled={busy}
                aria-pressed={!queue}
                onClick={() => {
                  pin("");
                  go({});
                }}
              >
                Browse
              </button>
              <button
                disabled={busy}
                aria-pressed={queue}
                onClick={() => !queue && go({ queue: true })}
              >
                To answer
              </button>
            </nav>
            <div className="q-search">
              <Search size={15} />
              <input
                aria-label="Find a question"
                placeholder="Find a question"
                value={search}
                onChange={(e) => query(e.target.value)}
              />
              {search ? (
                <button aria-label="Clear search" onClick={() => query("")}>
                  <X size={14} />
                </button>
              ) : (
                <kbd>/</kbd>
              )}
            </div>
            <div className="q-list">
              {list.map((v) => (
                <button
                  key={v.post.id}
                  disabled={busy}
                  aria-current={
                    !person && !page.ask && q?.post.id === v.post.id
                  }
                  onClick={() => {
                    if (!busy) select(v.post.id);
                  }}
                >
                  <span>{title(v)}</span>
                  <small>
                    {v.prompt.mode === "text" ? (
                      <AlignLeft size={14} />
                    ) : (
                      <ChartNoAxesColumn size={14} />
                    )}
                    {v.post.metadata.author === me
                      ? "You"
                      : v.post.metadata.name}{" "}
                    ·{" "}
                    {queue
                      ? v.prompt.mode === "text"
                        ? "Written"
                        : v.prompt.mode === "single"
                          ? "Pick one"
                          : "Pick several"
                      : replies(v.total)}
                    {answer(v, me) && <Check size={15} />}
                  </small>
                </button>
              ))}
              <PageEnd pages={browse} noun="questions" />
              {!list.length && browse.data && !browse.data.next && (
                <p>
                  {search
                    ? "No questions match this search."
                    : queue
                      ? "Nothing left in this queue."
                      : "No questions yet."}
                </p>
              )}
            </div>
            <div className="q-people">
              <small>
                People in view{" "}
                {identities.length > 3 && (
                  <button
                    className="q-expand"
                    aria-expanded={expanded}
                    onClick={() => expand(!expanded)}
                  >
                    {expanded ? "Show less" : "Show all " + identities.length}
                  </button>
                )}
              </small>
              {(expanded ? identities : identities.slice(0, 3)).map((id) => (
                <div className="q-person" key={id}>
                  <button
                    disabled={busy}
                    aria-current={person === id}
                    onClick={() => go({ person: id })}
                  >
                    <Avatar
                      name={name(id)}
                      identity={id === me ? undefined : id}
                    />
                    {id === me ? "My profile" : name(id)}
                  </button>
                  {id !== me && (
                    <button
                      className="q-direct"
                      title={"Compare with " + name(id)}
                      aria-label={"Compare with " + name(id)}
                      disabled={busy}
                      onClick={() => go({ person: id, compare: true })}
                    >
                      <ArrowLeftRight size={14} />
                      Compare
                    </button>
                  )}
                </div>
              ))}
            </div>
            <div className="q-keys">
              <kbd>J</kbd>
              <kbd>K</kbd> Browse
              {queue ? (
                <>
                  <kbd>S</kbd> Skip
                </>
              ) : page.compare ? (
                <>
                  <kbd>1–5</kbd> Filter
                </>
              ) : target && target !== me ? (
                <>
                  <kbd>C</kbd> Compare
                </>
              ) : null}
              <kbd>Esc</kbd>{" "}
              {path.length > 1 && page !== initial ? "Back" : "Close"}
            </div>
          </div>
          <fieldset
            onChange={() => {
              if (error) {
                fail("");
                retryAction.current = null;
              }
            }}
            tabIndex={-1}
            aria-busy={busy || loading}
            disabled={busy || savedButUpdating}
            key={
              page.id ??
              (page.ask ? "ask" : page.compare ? "pair" : (person ?? "home"))
            }
          >
            {page.ask ? (
              <div className="q-ask">
                <Ask
                  key={page.parent?.id}
                  parent={page.parent}
                  mode={page.mode}
                  submit={(body) =>
                    run(() => save(body, page.parent?.id ?? null))
                  }
                />
              </div>
            ) : !person ? (
              q ? (
                <Detail
                  key={q.post.id}
                  q={q}
                  choice={seed.current}
                  report={page.report}
                  published={() => {
                    void refresh().catch(() =>
                      fail("Refresh Home to see the new report."),
                    );
                  }}
                  end={queue ? null : <PageEnd pages={detail} noun="answers" />}
                  queue={
                    queue
                      ? {
                          count: Math.max(
                            list.length,
                            (browse.data?.total ?? 0) -
                              skipped.filter((id) =>
                                browse.data?.items.some(
                                  (v) => v.post.id === id,
                                ),
                              ).length,
                          ),
                          next: () => {
                            skip([...skipped, q.post.id]);
                            pin("");
                          },
                          view: () => go({ id: q.post.id }),
                        }
                      : undefined
                  }
                  me={me}
                  profile={profile}
                  thread={thread}
                  submit={(body, parents) =>
                    run(() => save(body, q.post.id, parents))
                  }
                  withdraw={(p) =>
                    run(async () => {
                      await request({
                        method: "withdraw",
                        id: p.id,
                        reason: "",
                      });
                    }, true)
                  }
                />
              ) : detail.pending || detail.error ? (
                <PageEnd pages={detail} noun="answers" />
              ) : !page.id && !browse.data ? (
                <PageEnd pages={browse} noun="questions" />
              ) : page.id ? (
                <p>This question is unavailable on this device.</p>
              ) : queue ? (
                <div className="q-empty q-finished" role="status">
                  <span>
                    <Check size={28} />
                  </span>
                  <h2>
                    {browse.data?.next
                      ? "Finding questions…"
                      : search
                        ? "No more matches"
                        : "You’re caught up"}
                  </h2>
                  {completed > 0 && (
                    <p>
                      {completed} {completed === 1 ? "answer" : "answers"}{" "}
                      published this session
                    </p>
                  )}
                  {skipped.length > 0 && (
                    <button className="q-primary" onClick={() => skip([])}>
                      Revisit skipped questions · {skipped.length}
                    </button>
                  )}
                  {search && (
                    <button onClick={() => query("")}>Clear search</button>
                  )}
                  <button
                    className={skipped.length ? "" : "q-primary"}
                    onClick={() => {
                      query("");
                      go({});
                    }}
                  >
                    Browse all questions
                  </button>
                  {browse.error && <PageEnd pages={browse} noun="questions" />}
                </div>
              ) : search ? (
                <p>No matching questions. Try a different search.</p>
              ) : (
                <div className="q-empty">
                  <MessageCircle size={32} />
                  <h2>Start a conversation</h2>
                  <p>
                    Ask the first question, or sync with someone to see theirs
                    here.
                  </p>
                  <button onClick={() => go({ ask: true })}>
                    Ask a question
                  </button>
                </div>
              )
            ) : (
              <>
                <div className="q-hero">
                  {page.compare && <Avatar name="You" />}
                  <Avatar
                    name={name(person)}
                    identity={person === me ? undefined : person}
                  />
                  <div>
                    <small>
                      {page.compare ? "Compare answers" : "Public profile"}
                    </small>
                    <h2>
                      {page.compare ? "You & " : ""}
                      {person === me ? "My profile" : name(person)}
                    </h2>
                    <details className="q-identity">
                      <summary>
                        Signing key · {person.slice(0, 8)}…{person.slice(-4)}
                      </summary>
                      <code>{person}</code>
                    </details>
                  </div>
                  {!page.compare && person !== me && (
                    <button
                      className="q-primary"
                      onClick={() => go({ person, compare: true })}
                    >
                      <ArrowLeftRight size={15} />
                      Compare with me
                    </button>
                  )}
                </div>
                {page.compare ? (
                  <Compare
                    key={person}
                    counts={history.data?.comparison}
                    filter={filter}
                    choose={choose}
                    items={items}
                    me={me}
                    other={person}
                    name={name(person)}
                    open={(id) => go({ id })}
                  />
                ) : (
                  <>
                    <nav className="q-tabs" aria-label="Public profile">
                      {(["answered", "asked", "featured"] as const).map((k) => (
                        <button
                          key={k}
                          aria-pressed={section === k}
                          onClick={() => replace({ section: k })}
                        >
                          {k === "featured" && <Star size={14} />}
                          {k === "answered"
                            ? "Answers"
                            : k === "asked"
                              ? "Questions asked"
                              : "Featured"}{" "}
                          {section === k && history.data?.total}
                        </button>
                      ))}
                    </nav>
                    <small>
                      {section === "featured"
                        ? "Answers selected for this profile"
                        : "Public posts available on this device"}
                    </small>
                    {items.map((v) =>
                      card(
                        v,
                        section === "asked" ? undefined : answer(v, person),
                      ),
                    )}
                    {history.data && !items.length && (
                      <p>
                        {section === "asked"
                          ? "No questions asked yet."
                          : section === "featured"
                            ? "No featured answers yet."
                            : "No public answers here yet."}
                      </p>
                    )}
                  </>
                )}
                <PageEnd
                  pages={history}
                  noun={
                    page.compare
                      ? "comparisons"
                      : section === "asked"
                        ? "questions"
                        : "answers"
                  }
                />
              </>
            )}
          </fieldset>
        </div>
      </dialog>
    </DraftOwner.Provider>
  );
}
function Ask({
  submit,
  parent,
  mode: initial,
}: {
  submit: (body: string) => void;
  parent?: Post;
  mode?: string;
}) {
  const key = (parent?.id ?? "new") + ":";
  const [mode, choose] = useDraft(key + "mode", initial ?? "single"),
    [labels, edit] = useDraft(key + "labels", ["", ""]),
    [question, ask] = useDraft(key + "question", ""),
    [context, describe] = useDraft(key + "description", "");
  const [addingContext, addContext] = useState(!!context);
  const options =
    mode === "text"
      ? []
      : labels.map((s, i) => ({ id: "o" + i, label: s.trim() }));
  const valid =
    question.trim() &&
    options.every(
      (o) => o.label && new TextEncoder().encode(o.label).length <= 120,
    ) &&
    new Set(options.map((o) => o.label)).size === options.length;
  return (
    <>
      <small>
        <Globe2 size={15} />
        Public question
      </small>
      <h2>Ask a question</h2>
      {parent && (
        <blockquote>
          In reply to {parent.metadata.name}
          <p>{content(parent).slice(0, 180)}</p>
        </blockquote>
      )}
      <input
        autoFocus
        aria-label="Question"
        placeholder="What are you curious about?"
        maxLength={300}
        value={question}
        onChange={(e) => ask(e.target.value)}
      />
      {addingContext ? (
        <textarea
          aria-label="Question context"
          autoFocus={!context}
          maxLength={6000}
          placeholder="Add details in Markdown"
          value={context}
          onChange={(e) => describe(e.target.value)}
        />
      ) : (
        <button className="q-add-context" onClick={() => addContext(true)}>
          <AlignLeft size={14} />
          Add context
        </button>
      )}
      <nav>
        {[
          ["text", "Written answer"],
          ["single", "Pick one"],
          ["multiple", "Pick several"],
        ].map(([id, label]) => (
          <button
            key={id}
            aria-pressed={mode === id}
            onClick={() => choose(id)}
          >
            {label}
          </button>
        ))}
      </nav>
      {options.map((o, i) => (
        <div className="q-row" key={o.id}>
          <span>{i + 1}</span>
          <input
            aria-label={"Choice " + (i + 1)}
            maxLength={120}
            placeholder={"Choice " + (i + 1)}
            value={labels[i]}
            onChange={(e) =>
              edit(labels.map((l, j) => (i === j ? e.target.value : l)))
            }
          />
          {options.length > 2 && (
            <button
              aria-label={"Remove choice " + (i + 1)}
              onClick={() => edit(labels.filter((_, j) => i !== j))}
            >
              ×
            </button>
          )}
        </div>
      ))}
      {options.length > 0 && options.length < 20 && (
        <button onClick={() => edit([...labels, ""])}>+ Add choice</button>
      )}
      {options.some((o) => new TextEncoder().encode(o.label).length > 120) ? (
        <p role="alert">Shorten each choice to 120 bytes.</p>
      ) : options.some(
          (o, i) =>
            o.label && options.some((b, j) => i !== j && o.label === b.label),
        ) ? (
        <p role="alert">Give each choice a distinct name.</p>
      ) : (
        <p>Each account can publish one answer and revise it later.</p>
      )}
      <button
        title="⌘ / Ctrl + Enter"
        aria-keyshortcuts="Meta+Enter Control+Enter"
        className="q-primary"
        disabled={!valid}
        onClick={() =>
          submit(
            encode(
              "question",
              options.length ? { mode, options } : { mode },
              "# " +
                question.trim() +
                (context.trim() ? "\n\n" + context.trim() : "") +
                (options.length
                  ? "\n\n" + options.map((o) => "- " + o.label).join("\n")
                  : ""),
            ),
          )
        }
      >
        Publish question<kbd aria-hidden="true">⌘ ↵</kbd>
      </button>
    </>
  );
}
const picks = (q: Question, ids?: string[] | null) =>
  q.prompt.options
    .filter((o) => ids?.includes(o.id))
    .map((o) => o.label)
    .join(", ");
function Response({ q, a }: { q: Question; a: Answer }) {
  return (
    <div>
      <strong>{picks(q, a.selection?.choice_ids)}</strong>
      <p>{q.prompt.mode === "text" ? content(a.post) : explanation(a.post)}</p>
    </div>
  );
}
type Queue = { count: number; next: () => void; view: () => void };
function Detail({
  end,
  queue,
  choice,
  report,
  published,
  q,
  me,
  profile,
  thread,
  submit,
  withdraw,
}: {
  q: Question;
  me: string;
  profile: (id: string) => React.ReactNode;
  thread: (p: Post) => void;
  submit: (body: string, parents: string[]) => void;
  withdraw: (p: Post) => void;
  end: React.ReactNode;
  queue?: Queue;
  choice?: string;
  report?: Post;
  published: () => void;
}) {
  const mine = q.answers.filter((a) => a.post.metadata.author === me);
  const valid = q.answers.filter((a) => a.selection);
  const roots = [...new Map(mine.map((a) => [root(a.post), a.post])).values()];
  const [confirm, setConfirm] = useState("");
  const [results, setResults] = useState(!!report);
  const multiple = q.prompt.mode === "multiple";
  const prior = useRef(q);
  useEffect(() => {
    prior.current = q;
  }, [q]);
  return (
    <>
      <div className="q-meta">
        <small>
          {profile(q.post.metadata.author)} ·{" "}
          {queue
            ? queue.count + " to answer"
            : replies(q.total) + " on this device"}
        </small>
        {queue ? (
          <button className="q-skip" aria-keyshortcuts="s" onClick={queue.next}>
            Skip <ChevronRight size={15} />
          </button>
        ) : (
          q.prompt.mode !== "text" && (
            <button
              aria-expanded={results}
              onClick={() => setResults(!results)}
            >
              <ChartNoAxesColumn size={16} />
              {results ? "Back to poll" : "Poll reports"}
            </button>
          )
        )}
      </div>
      <h2>{title(q)}</h2>
      {description(q) && (
        <div className="q-context">
          <PostContent
            body={description(q)}
            attachments={q.post.metadata.attachments}
            full
          />
        </div>
      )}
      {q.post.metadata.attachments.length > 0 && (
        <button onClick={() => thread(q.post)}>
          View attachments in thread <ArrowUpRight size={14} />
        </button>
      )}
      {!q.current && (
        <p>
          This version has been revised. Its answers stay with this version.
        </p>
      )}
      {!!q.unresolved && !queue && (
        <p>{q.unresolved} unresolved · excluded from totals</p>
      )}
      {results ? (
        <PollResults q={q} me={me} source={report} published={published} />
      ) : (
        <>
          {roots.length === 1 && mine.length > 8 ? (
            <p>
              This answer has more than eight concurrent versions. Resolve the
              extra versions in the thread history before merging here.
            </p>
          ) : roots.length > 1 ? (
            <p>Multiple answers found. Withdraw extra answers to count one.</p>
          ) : (
            <Editor
              key={mine.map((a) => a.post.id).join()}
              q={q}
              previous={prior.current}
              queue={queue}
              choice={choice}
              mine={mine}
              multiple={multiple}
              submit={submit}
            />
          )}
          {roots.map((p) => (
            <div key={p.id}>
              {roots.length > 1 && <p>{content(p)}</p>}
              {confirm === p.id ? (
                <>
                  <p>
                    Withdraw this answer and its revisions? Others may retain
                    copies.
                  </p>
                  <button onClick={() => withdraw(p)}>
                    Confirm withdrawal
                  </button>
                  <button onClick={() => setConfirm("")}>Cancel</button>
                </>
              ) : (
                <button className="q-withdraw" onClick={() => setConfirm(p.id)}>
                  Withdraw answer
                </button>
              )}
            </div>
          ))}
        </>
      )}
      {queue ? (
        <button className="q-reveal" onClick={queue.view}>
          See results & discussion <ArrowUpRight size={14} />
        </button>
      ) : (
        !results && (
          <>
            <div className="q-discussion">
              <h3>Public answers</h3>
              <button onClick={() => thread(q.post)}>
                <MessageCircle size={15} />
                Open thread
              </button>
            </div>
            {valid
              .filter((a) => a.post.metadata.author !== me)
              .map((a) => (
                <article className="q-reply" key={a.post.id}>
                  {profile(a.post.metadata.author)}
                  <Response q={q} a={a} />
                  <button className="q-link" onClick={() => thread(a.post)}>
                    Reply <ArrowUpRight size={14} />
                  </button>
                </article>
              ))}
            {end}
          </>
        )
      )}
    </>
  );
}
function Editor({
  queue,
  choice,
  previous,
  q,
  mine,
  multiple,
  submit,
}: {
  q: Question;
  previous: Question;
  queue?: Queue;
  choice?: string;
  mine: Answer[];
  multiple: boolean;
  submit: (body: string, parents: string[]) => void;
}) {
  const a = mine[0],
    written = q.prompt.mode === "text";
  const draft = q.post.id + ":" + mine.map((v) => v.post.id).join();
  const [editing, edit] = useDraft(draft + "editing", !a?.selection),
    [ids, pick] = useDraft<string[]>(
      draft + "ids",
      a?.selection?.choice_ids ?? [],
      (saved) =>
        !a && choice && q.prompt.options.some((o) => o.id === choice)
          ? multiple
            ? [...new Set([...saved, choice])]
            : [choice]
          : saved,
    ),
    [text, write] = useDraft(
      draft + "text",
      a ? (written ? content(a.post) : explanation(a.post)) : "",
    ),
    [feature, show] = useDraft(
      draft + "feature",
      a?.selection?.profile ?? false,
    );
  useEffect(() => {
    // Keep the explicit Home choice when the ballot unmounts to show reports.
    if (choice && !a && ids.includes(choice)) pick(ids);
  }, [choice]);
  const cancel = () => {
    pick(a.selection?.choice_ids ?? []);
    write(written ? content(a.post) : explanation(a.post));
    show(!!a.selection?.profile);
    edit(false);
    requestAnimationFrame(() =>
      document.querySelector<HTMLButtonElement>(".q-edit")?.focus(),
    );
  };
  const choices = q.prompt.options.map((o) => {
    const fraction = (previous.counts[o.id] ?? 0) / (previous.total || 1);
    const count = q.counts[o.id] ?? 0;
    const selected = ids.includes(o.id);
    return (
      <label className="q-option" key={o.id} data-selected={selected}>
        {!queue && (
          <span
            className="q-fill"
            style={
              {
                "--start": fraction,
                transform: "scaleX(" + count / (q.total || 1) + ")",
              } as React.CSSProperties
            }
          />
        )}
        <input
          type={multiple ? "checkbox" : "radio"}
          aria-label={o.label}
          name="answer"
          disabled={!editing}
          checked={selected}
          onChange={() =>
            pick(
              !multiple
                ? [o.id]
                : selected
                  ? ids.filter((i) => i !== o.id)
                  : [...ids, o.id],
            )
          }
        />
        <span>{o.label}</span>
        {!queue && (
          <span className="q-metric">
            {count} <b>{shareOf(count, q.total)}</b>
          </span>
        )}
      </label>
    );
  });
  if (!editing)
    return (
      <article className="q-ballot">
        <h3>
          {written
            ? "Your response"
            : multiple
              ? "Multiple choice · % of respondents"
              : "Single choice"}
        </h3>
        {choices}
        <article className="q-saved">
          <small>Your answer{feature ? " · Featured" : ""}</small>
          <Response q={q} a={a} />
          <button
            className="q-edit"
            onClick={() => {
              edit(true);
              requestAnimationFrame(() =>
                document
                  .querySelector<HTMLElement>(
                    ".q-ballot input:checked,.q-ballot textarea",
                  )
                  ?.focus(),
              );
            }}
          >
            <Pencil size={14} />
            Edit answer
          </button>
        </article>
      </article>
    );
  return (
    <article className="q-ballot">
      <h3>
        {mine.length > 1
          ? "Merge your answers"
          : written
            ? "Your answer"
            : multiple
              ? queue
                ? "Pick one or more"
                : "Pick one or more · % of respondents"
              : "Pick one"}
      </h3>
      {mine.length > 1 &&
        mine.map((v) => <p key={v.post.id}>{content(v.post)}</p>)}
      {choices}
      <textarea
        aria-label={written ? "Write your answer" : "Explain your choice"}
        placeholder={
          written ? "Write your answer" : "Explain your choice (optional)"
        }
        value={text}
        onChange={(e) => write(e.target.value)}
      />
      <div className="q-submit">
        <label>
          <input
            type="checkbox"
            checked={feature}
            onChange={(e) => show(e.target.checked)}
          />
          Feature on my profile
        </label>

        {a?.selection && (
          <button className="q-cancel" onClick={cancel}>
            Cancel
          </button>
        )}
        <button
          title="⌘ / Ctrl + Enter"
          aria-keyshortcuts="Meta+Enter Control+Enter"
          className="q-primary"
          disabled={
            written
              ? !text.trim() || text.trim().startsWith("<!--mdt-")
              : !ids.length
          }
          onClick={() =>
            submit(
              encode(
                "answer",
                { choice_ids: written ? undefined : ids, profile: feature },
                (written ? "" : "**My answer: " + picks(q, ids) + "**\n\n") +
                  text.trim(),
              ),
              mine.slice(0, 8).map((v) => v.post.id),
            )
          }
        >
          {mine.length > 1
            ? "Merge answers"
            : a
              ? "Save answer"
              : queue
                ? "Publish & next"
                : "Publish answer"}
          <kbd aria-hidden="true">⌘ ↵</kbd>
        </button>
      </div>
      <small className="q-notice">
        <Globe2 size={13} />
        Public even when unfeatured. Previous answers may remain visible.
      </small>
    </article>
  );
}
function Compare({
  counts,
  filter,
  choose,
  items,
  me,
  other,
  name,
  open,
}: {
  counts?: Comparison;
  filter: Filter;
  choose: (k: Filter) => void;
  items: Question[];
  me: string;
  other: string;
  name: string;
  open: (id: string) => void;
}) {
  const [recent, keep] = useState(counts);
  useEffect(() => {
    if (counts) keep(counts);
  }, [counts]);
  const totals = counts ?? recent;
  if (!totals) return null;
  const shared = totals.same + totals.different + totals.written;
  const sizes = {
    All: shared + totals.only_one,
    Same: totals.same,
    Different: totals.different,
    Written: totals.written,
    "Only one": totals.only_one,
  };
  const rows = items.flatMap((q) => {
    const a = answer(q, me),
      b = answer(q, other);
    if (!a && !b) return [];
    const key = (v: Answer) =>
      [...(v.selection?.choice_ids ?? [])].sort().join(",");
    return [
      {
        q,
        a,
        b,
        kind:
          !a || !b
            ? "Only one"
            : q.prompt.mode === "text"
              ? "Written"
              : key(a) === key(b)
                ? "Same"
                : "Different",
      },
    ];
  });
  return (
    <>
      <div className="q-summary">
        <span>
          {shared} shared {shared === 1 ? "question" : "questions"}
        </span>
        <span>Public answers on this device</span>
      </div>
      <div className="q-spectrum" aria-hidden>
        {(["Same", "Different", "Written"] as const).map((k) => (
          <span
            data-kind={k}
            key={k}
            hidden={!sizes[k]}
            style={{ flex: sizes[k] }}
          />
        ))}
      </div>
      <nav className="q-tabs">
        {(Object.keys(filters) as Filter[]).map((k) => (
          <button
            data-kind={k}
            key={k}
            aria-pressed={k === filter}
            onClick={() => choose(k)}
          >
            {k} {sizes[k]}
          </button>
        ))}
      </nav>
      {counts && !sizes[filter] && (
        <div className="q-empty">
          <p>
            {sizes.All
              ? "No answers in this filter."
              : "No public answers to compare here yet."}
          </p>
          {sizes.All > 0 && (
            <button onClick={() => choose("All")}>Show all answers</button>
          )}
        </div>
      )}
      {rows
        .filter((r) => filter === "All" || filter === r.kind)
        .map(({ q, a, b, kind }) => (
          <button
            className="q-compare"
            key={q.post.id}
            onClick={() => open(q.post.id)}
          >
            <div className="q-heading">
              <h3>{title(q)}</h3>
              <small data-kind={kind}>{kind}</small>
              <ChevronRight size={15} />
            </div>
            <div className="q-pair">
              {[a, b].map((v, i) => (
                <div key={i}>
                  <small>
                    <Avatar
                      name={i ? name : "You"}
                      identity={i ? other : undefined}
                    />
                    {i ? name : "You"}
                  </small>
                  {v ? (
                    <Response q={q} a={v} />
                  ) : (
                    <p>{i ? "No answer available" : "Answer this too →"}</p>
                  )}
                </div>
              ))}
            </div>
          </button>
        ))}
    </>
  );
}
function Avatar({ name, identity }: { name: string; identity?: string }) {
  return (
    <span
      aria-hidden
      className="q-avatar"
      data-me={!identity}
      style={
        identity
          ? {
              filter:
                "hue-rotate(" +
                (parseInt(identity.slice(0, 4), 16) % 360) +
                "deg)",
            }
          : undefined
      }
    >
      {name
        .split(" ")
        .map((s) => s[0])
        .join("")
        .slice(0, 2)}
    </span>
  );
}
