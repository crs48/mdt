import { useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  ArrowRight,
  ArrowUp,
  ArrowDown,
  Bookmark,
  Check,
  ChevronDown,
  Compass,
  Info,
  LockKeyhole,
  RefreshCw,
  Search,
  Shuffle,
  SlidersHorizontal,
  Sparkles,
  X,
  Plus,
  LoaderCircle,
  Globe,
  Undo2,
} from "lucide-react";
import type { Post, Snapshot } from "../types";
import { plain } from "../relations";
import { Seal, timeLabel } from "../FeedTools";
import {
  rank,
  classify,
  suggestInterests,
  type Labels,
  type Ranked,
} from "./rank";
import {
  sources,
  applyTerms,
  persist,
  loadPreferences,
  defaults,
  empty,
  loadPage,
  labelKey,
  cachedLabels,
  isLoopback,
  type Page,
  type Provider,
  type Source,
  type Preferences,
  type Rules,
} from "./client";
import "./discover.css";

const views = {
  forYou: "For you",
  around: "Around you",
  people: "People",
  surprise: "Surprise me",
  latest: "Latest",
};
type View = keyof typeof views;
type Props = {
  self: string;
  pilot?: boolean;
  contacts: Snapshot["contacts"];
  providerRevision: number;
  configure: () => void;
  open: (post: Post) => void;
};
const intents = [
  "ask",
  "offer",
  "invitation",
  "question",
  "opinion",
  "share",
  "story",
  "update",
  "promotion",
];
const nameOf = (p: Provider) =>
  [
    p.provider === "local"
      ? "Local"
      : p.provider === "claude"
        ? "Claude"
        : "Codex",
    p.model,
    p.endpoint,
  ]
    .filter(Boolean)
    .join(" · ");
const remote = (s: Source) => s === "network" || s === "community";
const personal = (s: Source) => s === "likes" || s === "archive";
const textOf = (p: Post) =>
  p.id.startsWith("ca:") || p.id.startsWith("x-like:") ? p.body : plain(p);
const reason = (s: string) => s.replace(/ \([+-][0-9.]+\)$/, "");
const nextTerm = (labels: Labels) => labels.topics[0] || labels.intents[0];

export default function Discover({
  self,
  contacts,
  configure,
  providerRevision,
  open,
  pilot,
}: Props) {
  const [source, setSource] = useState<Source>(pilot ? "likes" : "local");
  const [view, setView] = useState<View>("forYou");
  const [origin, setOrigin] = useState("");
  const [entry, setEntry] = useState("");
  const [query, setQuery] = useState("");
  const [page, setPage] = useState<Page>(empty);
  const [started, setStarted] = useState(false);
  const [pending, setPending] = useState(!!pilot);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [prefError, setPrefError] = useState("");
  const [prefs, setPrefs] = useState(defaults);
  const [previous, undo] = useState<Preferences>();
  const [filter, setFilter] = useState("");
  const [limit, setLimit] = useState(24);
  const [seed, setSeed] = useState(() => Date.now());
  const [showPrefs, setShowPrefs] = useState(false);
  const [prompt, setPrompt] = useState("");
  const [provider, setProvider] = useState<Provider>();
  const target = useRef<Promise<Provider | undefined>>(
    Promise.resolve(undefined),
  );
  const [draft, setDraft] = useState<Rules>();
  const [term, setTerm] = useState("");
  const [explain, setExplain] = useState("");
  const [expanded, expand] = useState("");
  const [work, setWork] = useState("");
  const [aiLabels, setAI] = useState<Record<string, Labels>>({});
  const [corrections, setCorrections] = useState<Record<string, Labels>>({});
  const [scan, setScan] = useState<{
    count: number;
    topics: ReturnType<typeof suggestInterests>;
    partial: boolean;
  }>();
  const [scanning, setScanning] = useState(false);
  const [confirmation, setConfirmation] = useState<"settings" | "cache">();
  const [cacheCleared, setCacheCleared] = useState(false);
  const launch = useRef<Promise<boolean> | null>(null);
  const request = useRef(0),
    scanId = useRef(0),
    activeAI = useRef("");
  const archive = personal(source),
    external = remote(source);
  const allowRequest = source !== "network" || !!origin;
  const filteredViews = Object.entries(views).filter(
    ([key]) =>
      !(archive && (key === "people" || key === "around")) &&
      !(source === "community" && key === "around"),
  );
  function cancel() {
    const id = activeAI.current;
    activeAI.current = "";
    setWork("");
    if (id) void invoke("vibe_cancel", { id }).catch(() => {});
  }
  useEffect(() => {
    let live = true;
    setProvider(undefined);
    setAI({});
    target.current = invoke<Provider>("discover_provider")
      .then((p) => {
        if (live) setProvider(p);
        return p;
      })
      .catch(() => undefined);
    return () => {
      live = false;
      cancel();
    };
  }, [providerRevision]);
  useEffect(() => {
    let live = true;
    void loadPreferences()
      .then((p) => {
        if (live) setPrefs(p);
      })
      .catch((e) => {
        if (live) setPrefError(String(e));
      })
      .finally(() => {
        if (live) setLoading(false);
      });
    void invoke<string>("discover_origin")
      .then((s) => {
        if (live) setOrigin(s);
      })
      .catch(() => {});
    async function startPilot() {
      const initial = request.current;
      // The native launch flag is consumed once, even if React replays the effect.
      launch.current ??= invoke<boolean>("community_archive_start").catch(
        () => false,
      );
      const start = await launch.current;
      // A source change or search while checking the launcher takes priority.
      if (!live || request.current !== initial) return;
      if (start !== true) return search("likes", "");
      changeSource("community");
      // The native reader checks its cache before requesting a credential.
      return search("community", "");
    }
    if (pilot) void startPilot();
    else void search("local", "");
    return () => {
      live = false;
      request.current++;
      scanId.current++;
      cancel();
    };
  }, []);

  function save(next: Preferences) {
    if (loading || prefError) return;
    undo(prefs);
    setPrefs(next);
    setDraft(undefined);
    void persist("discover_save_settings", { settings: next }).catch((e) =>
      setPrefError(String(e)),
    );
  }
  function feedback(t: string, side: "more" | "less") {
    if (!t.trim()) return;
    const word = t.toLowerCase().trim();
    if (prefs[side].includes(word))
      save({ ...prefs, [side]: prefs[side].filter((x) => x !== word) });
    else save(applyTerms(prefs, { more: [], less: [], [side]: [word] }));
    setTerm("");
  }
  async function clear() {
    cancel();
    request.current++;
    setPending(false);
    scanId.current++;
    setScanning(false);
    setScan(undefined);
    setPrompt("");
    setTerm("");
    setDraft(undefined);
    setConfirmation(undefined);
    try {
      setLoading(true);
      await persist("discover_reset");
      setAI({});
      setCorrections({});
      undo(undefined);
      setPrefs(defaults);
      setPrefError("");
      setError("");
    } catch (e) {
      setPrefError(String(e));
    } finally {
      setLoading(false);
    }
  }
  async function clearCommunityCache() {
    const token = ++request.current;
    setPending(true);
    setError("");
    setConfirmation(undefined);
    try {
      await invoke<void>("community_archive_clear");
      if (token !== request.current) return;
      changeSource("community");
      setCacheCleared(true);
    } catch (e) {
      if (token === request.current) {
        setError(String(e));
        setPending(false);
      }
    }
  }
  function changeSource(next: Source) {
    request.current++;
    cancel();
    setSource(next);
    setConfirmation(undefined);
    setCacheCleared(false);
    setEntry("");
    setQuery("");
    setStarted(false);
    setPage(empty);
    setAI({});
    setCorrections({});
    setFilter("");
    setView("forYou");
    setLimit(24);
    setExplain("");
    expand("");
    setPending(false);
    setError("");
    if (!remote(next)) void search(next, "");
  }
  async function search(
    s: Source,
    text: string,
    mode: "first" | "append" | "refresh" = "first",
  ) {
    const token = ++request.current;
    const append = mode === "append";
    const refresh = mode === "refresh";
    setPending(true);
    setCacheCleared(false);
    setConfirmation(undefined);
    setError("");
    setStarted(true);
    setQuery(text);
    setExplain("");
    if (mode === "first") {
      setPage(empty);
      setLimit(24);
      setAI({});
      setCorrections({});
      setFilter("");
    }
    try {
      const first = append ? page.next : null;
      const result = await loadPage(s, text, first, origin, refresh);
      // This optional file is capped at 2,000 likes. Rank the whole sample
      // together without making any additional requests to external sources.
      if (s === "likes") {
        for (
          let i = 0;
          result.next && i < 24 && result.posts.length < 2000;
          i++
        ) {
          if (token !== request.current) return;
          const next = await loadPage(s, text, result.next, origin);
          result.posts.push(...next.posts);
          result.next = next.next;
        }
      }
      if (token !== request.current) return;
      const pool = append ? [...page.posts, ...result.posts] : result.posts;
      const posts = Array.from(new Map(pool.map((p) => [p.id, p])).values());
      setPage({ ...result, posts });
      if (refresh) {
        setCorrections({});
        setLimit(24);
        expand("");
      }
      if (s === "local") {
        const ids = result.posts.map((p) => p.id);
        const lookup = target.current;
        const configured = await lookup;
        const [human, machine] = await Promise.all([
          invoke<Record<string, Labels>>("discover_annotations", {
            method: "reader",
            version: "1",
            ids,
          }),
          configured ? cachedLabels(ids, configured) : Promise.resolve({}),
        ]);
        if (token !== request.current) return;
        setCorrections((old) => ({ ...old, ...human }));
        if (lookup === target.current) setAI((old) => ({ ...old, ...machine }));
      }
    } catch (e) {
      if (token === request.current) setError(String(e));
    } finally {
      if (token === request.current) setPending(false);
    }
  }
  async function scanArchive(preview = false) {
    const token = ++scanId.current;
    setScanning(true);
    setError("");
    try {
      let cursor: Page["next"] = null;
      const rows: Post[] = [];
      for (let i = 0; i < 120 && rows.length < 5000; i++) {
        const page: Page = await loadPage("archive", "", cursor, "");
        if (token !== scanId.current) return;
        rows.push(...page.posts);
        cursor = page.next;
        if (!cursor) break;
      }
      const topics = suggestInterests(rows);
      if (preview && topics.length)
        setDraft({ more: topics.slice(0, 5).map((t) => t.topic), less: [] });
      setScan({
        count: rows.length,
        topics,
        partial: !!cursor,
      });
    } catch (e) {
      if (token === scanId.current) setError(String(e));
    } finally {
      if (token === scanId.current) setScanning(false);
    }
  }

  async function model(post?: Post) {
    if (!provider || activeAI.current) return;
    const id = crypto.randomUUID();
    activeAI.current = id;
    setWork(post?.id || "draft");
    setError("");
    try {
      if (post) {
        const result = await invoke<Labels>("discover_classify", {
          target: provider,
          id,
          postId: post.id,
        });
        if (activeAI.current !== id) return;
        const key = await labelKey(provider);
        if (activeAI.current !== id) return;
        setAI((old) => ({ ...old, [post.id]: result }));
        await persist("discover_save_annotations", {
          entries: { [post.id]: result },
          ...key,
        });
      } else {
        const rules = await invoke<Rules>("discover_draft", {
          id,
          target: provider,
          prompt: prompt.trim(),
        });
        if (activeAI.current === id) setDraft(rules);
      }
    } catch (e) {
      if (activeAI.current === id) setError(String(e));
    } finally {
      if (activeAI.current === id) {
        activeAI.current = "";
        setWork("");
      }
    }
  }
  function correct(post: Post, labels: Labels, t: string) {
    const next = {
      ...labels,
      intents: labels.intents.includes(t)
        ? labels.intents.filter((i) => i !== t)
        : [...labels.intents, t],
      evidence: {},
    };
    setCorrections((old) => ({ ...old, [post.id]: next }));
    if (source === "local")
      void persist("discover_save_annotations", {
        entries: { [post.id]: next },
        method: "reader",
        version: "1",
      }).catch((e) => setError(String(e)));
  }

  const rules = draft ? applyTerms(prefs, draft) : prefs;
  const labels = useMemo(
    () =>
      Object.fromEntries(
        page.posts.map((p) => [
          p.id,
          corrections[p.id] ?? aiLabels[p.id] ?? classify(p),
        ]),
      ),
    [page, corrections, aiLabels],
  );
  const result = useMemo(
    () =>
      rank(page.posts, {
        ...rules,
        self,
        following: contacts.map((c) => c.author),
        includeSelf: archive,
        labels,
        seed,
      }),
    [page, rules, self, contacts, archive, labels, seed],
  );
  const latest = useMemo(
    () =>
      rank(page.posts, { self, includeSelf: true, labels }).forYou.sort(
        (a, b) => b.post.metadata.created_at - a.post.metadata.created_at,
      ),
    [page, self, labels],
  );
  const entries =
    view === "people" ? [] : view === "latest" ? latest : result[view];
  const visible = filter
    ? entries.filter((row) => row.labels.intents.includes(filter))
    : entries;
  const suggestions = useMemo(() => suggestInterests(page.posts, 7), [page]);
  const safeToSave = !loading && !prefError;
  function bookmark(post: Post) {
    const saves = { ...prefs.saves };
    if (saves[post.id]) delete saves[post.id];
    else saves[post.id] = Date.now();
    save({ ...prefs, saves });
  }
  function postRow(row: Ranked, person = false) {
    const { post: p, labels: l } = row,
      m = p.metadata,
      shown = explain === p.id,
      full = expanded === p.id;
    const topic = nextTerm(l),
      text = textOf(p),
      saved = !!prefs.saves[p.id];
    const why =
      view === "latest"
        ? "Newest first"
        : view === "surprise"
          ? "Shuffled sample"
          : reason(row.reasons[0]);
    const canClassify =
      provider &&
      source === "local" &&
      !m.source &&
      (isLoopback(provider) || m.author === self);
    const selected = (side: "more" | "less") =>
      !!topic && prefs[side].includes(topic);
    return (
      <article className="dc-post" key={p.id}>
        {!person && <Seal id={m.author === "unknown" ? p.id : m.author} />}
        <div className="dc-text">
          <div className="dc-line dc-by">
            {!person && (
              <strong>
                {source === "archive" ? "You" : m.name || m.author.slice(0, 12)}
              </strong>
            )}
            {source === "community" && m.source?.account !== m.name && (
              <span>{m.source?.account}</span>
            )}
            <time>{timeLabel(m.created_at)}</time>
            <span className="dc-end dc-kind">
              {l.intents.slice(0, 2).join(" · ")}
            </span>
          </div>
          <p dir="auto">
            {full ? text : text.slice(0, 490)}
            {text.length > 490 && (
              <button onClick={() => expand(full ? "" : p.id)}>
                {full ? "Less" : "… Read more"}
              </button>
            )}
          </p>
          <div className="dc-actions dc-line">
            <button
              aria-expanded={shown}
              onClick={() => setExplain(shown ? "" : p.id)}
              className="dc-reason"
            >
              <Info />
              {why}
            </button>
            <div className="dc-line dc-end">
              {source === "local" && (
                <button onClick={() => open(p)}>
                  Open <ArrowRight />
                </button>
              )}
              {m.source &&
                ["community", "likes", "archive"].includes(source) && (
                  <button
                    onClick={() =>
                      void navigator.clipboard
                        .writeText(
                          "https://x.com/i/status/" + m.source!.post_id,
                        )
                        .then(() => setCopied(p.id))
                        .catch(() => setError("Couldn’t copy the link."))
                    }
                  >
                    {copied === p.id ? "Copied" : "Copy link"}
                  </button>
                )}
              {topic &&
                (["more", "less"] as const).map((side) => (
                  <button
                    key={side}
                    title={side + " " + topic}
                    aria-label={side + " " + topic}
                    aria-pressed={selected(side)}
                    disabled={!safeToSave}
                    onClick={() => feedback(topic, side)}
                  >
                    {side === "more" ? <ArrowUp /> : <ArrowDown />}
                    {side === "more" ? "More" : "Less"}
                  </button>
                ))}
              <button
                title={
                  saved
                    ? "Remove private Discover save"
                    : "Save privately in Discover"
                }
                aria-label="Save privately in Discover"
                aria-pressed={saved}
                disabled={!safeToSave}
                onClick={() => bookmark(p)}
              >
                <Bookmark fill={saved ? "currentColor" : "none"} />
              </button>
            </div>
          </div>
          {shown && (
            <div className="dc-inspect">
              <h3>Why this post?</h3>
              <small>
                {sources[source]} ·{" "}
                {view === "latest"
                  ? "Chronological order includes your own posts and follows."
                  : view === "surprise"
                    ? "Shuffled, with unrelated posts first."
                    : row.reasons.join(" · ")}
              </small>
              <h3>
                {corrections[p.id]
                  ? "Your labels"
                  : aiLabels[p.id]
                    ? provider?.model || provider?.provider
                    : "Local text rules"}
              </h3>
              <small>
                {l.topics.join(", ") || "No topic identified"}
                {Object.keys(l.evidence).length > 0 &&
                  " · " +
                    Object.entries(l.evidence)
                      .slice(0, 4)
                      .map(([tag, fragment]) => tag + " “" + fragment + "”")
                      .join(", ")}
              </small>
              <div className="dc-line dc-tags">
                {intents.map((t) => (
                  <button
                    key={t}
                    aria-pressed={l.intents.includes(t)}
                    onClick={() => correct(p, l, t)}
                  >
                    {t}
                  </button>
                ))}
              </div>
              <small>
                Edit the intent labels above. Changes stay{" "}
                {source === "local"
                  ? "in this profile"
                  : "in this sample until you reload it"}
                . {topic && "More and Less adjust “" + topic + "”."}
              </small>
              {canClassify && !corrections[p.id] && (
                <>
                  <h3>Compare with Vibe</h3>
                  <small>
                    Send up to 4 KB of this public post to {nameOf(provider)}.
                    No chat history or other posts.
                  </small>
                  {aiLabels[p.id] && (
                    <small>
                      Original rules ·{" "}
                      {classify(p).intents.join(", ") || "No intent detected"}
                    </small>
                  )}
                  <button
                    className="dc-border"
                    disabled={!!work}
                    onClick={() => void model(p)}
                  >
                    <Sparkles />
                    {work === p.id ? "Reading…" : "Analyze this post"}
                  </button>
                </>
              )}
            </div>
          )}
        </div>
      </article>
    );
  }
  const [copied, setCopied] = useState("");
  const showEmpty =
    (!visible.length && view !== "people") ||
    (view === "people" && !result.people.length);
  const warm = `${page.posts.length.toLocaleString()} loaded${page.next ? " · more available" : ""}`;
  const copy =
    source === "network"
      ? `A search sends your query to ${origin || "the configured tracker"}. Leave it blank for recent posts. Reading here never announces your device as a peer.`
      : source === "community"
        ? "MDT sends your query to analytics.community-archive.org only when a page isn’t cached here or you choose Refresh from Archive. Your preferences stay here."
        : source === "archive"
          ? "Your private X imports. Try ranking your past writing. No network or AI requests."
          : source === "likes"
            ? "Private test sample. X omits the writers’ names. These likes don’t train your feed."
            : "Public posts already on this device. Use the MDT tracker to look farther.";
  const topicChoices = (items: { topic: string; count: number }[]) => (
    <div className="dc-line dc-tags">
      {items.map(({ topic, count }) => (
        <button
          key={topic}
          disabled={!safeToSave}
          aria-pressed={prefs.more.includes(topic)}
          onClick={() => feedback(topic, "more")}
        >
          {prefs.more.includes(topic) ? <Check /> : <Plus />}
          {topic} <span>{count}</span>
        </button>
      ))}
    </div>
  );
  return (
    <div className="dc">
      <div className="dc-top dc-line">
        <label className="dc-source">
          {external ? <Globe /> : <LockKeyhole />}
          <select
            aria-label="Discovery source"
            value={source}
            onChange={(e) => changeSource(e.target.value as Source)}
          >
            {Object.entries(sources).map(([s, label]) => (
              <option key={s} value={s}>
                {label}
              </option>
            ))}
          </select>
          <ChevronDown />
        </label>
        <button
          className="dc-end dc-border"
          aria-expanded={showPrefs}
          onClick={() => {
            setConfirmation(undefined);
            setShowPrefs(!showPrefs);
          }}
        >
          <SlidersHorizontal />
          Tune feed
          {prefs.more.length + prefs.less.length > 0 && (
            <span>{prefs.more.length + prefs.less.length}</span>
          )}
        </button>
      </div>
      <form
        className="dc-line dc-search"
        onSubmit={(e) => {
          e.preventDefault();
          if (!pending && allowRequest) {
            setView(entry.trim() ? "latest" : "forYou");
            void search(source, entry.trim());
          }
        }}
      >
        <Search />
        <input
          type="search"
          autoComplete="off"
          value={entry}
          maxLength={source === "community" ? 240 : 512}
          onChange={(e) => setEntry(e.target.value)}
          aria-label="Search selected source"
          placeholder={
            source === "community"
              ? "Search tweets or @handle"
              : `Search ${sources[source].toLowerCase()}`
          }
        />
        <button
          className="dc-primary"
          type="submit"
          disabled={pending || !allowRequest}
        >
          {pending ? (
            <LoaderCircle className="dc-spin" />
          ) : entry.trim() ? (
            "Search"
          ) : external ? (
            "Load recent"
          ) : (
            "Refresh"
          )}
        </button>
      </form>
      <small className="dc-help">{copy}</small>
      {source === "likes" &&
        !draft &&
        !prefs.more.length &&
        !!page.posts.length && (
          <div className="dc-banner">
            <strong>Which of your old likes still speak to you?</strong>
            <small>
              Try the five topics that appear most often in your X posts.
              Compare the result with Latest before saving any changes.
            </small>
            <div className="dc-line">
              <button
                disabled={!safeToSave || scanning || !!work}
                className="dc-primary"
                onClick={() => void scanArchive(true)}
              >
                {scanning ? "Reading your posts…" : "Try my topics"}{" "}
                <ArrowRight />
              </button>
              {scan && !scan.topics.length && (
                <small>No recurring topics found in your imports.</small>
              )}
            </div>
          </div>
        )}
      {source === "community" && (
        <>
          <small>
            Carvalho, F. (2024). Community Archive [Data set].
            www.community-archive.org
            {page.fetched_at && (
              <>
                {" "}
                · Accessed{" "}
                {new Date(page.fetched_at * 1000).toLocaleDateString()}
              </>
            )}
          </small>
          {page.cache && (
            <div className="dc-line dc-cache">
              <small
                role="status"
                className={page.cache === "unavailable" ? "dc-warn" : undefined}
              >
                {page.cache === "hit"
                  ? "From device" +
                    (page.fetched_at ? " · " + timeLabel(page.fetched_at) : "")
                  : page.cache === "stored"
                    ? "Saved on device"
                    : "Couldn’t save this page. Loading it again may use another request."}
              </small>
              <button
                className="dc-end dc-border"
                disabled={pending}
                onClick={() => void search("community", query, "refresh")}
              >
                <RefreshCw /> Refresh from Archive
              </button>
            </div>
          )}
        </>
      )}
      {(error || prefError) && (
        <div role="alert" className="dc-banner">
          {prefError || error}
          {prefError && (
            <button onClick={() => setShowPrefs(true)}>Manage settings</button>
          )}
        </div>
      )}
      {work && (
        <button className="dc-border" onClick={cancel}>
          <X />
          Cancel model request
        </button>
      )}
      {showPrefs && (
        <div className="dc-panel">
          <div className="dc-line">
            <h2>Your interests</h2>
            {previous && (
              <button
                className="dc-end"
                disabled={!safeToSave}
                onClick={() => {
                  save(previous);
                  undo(undefined);
                }}
              >
                <Undo2 />
                Undo
              </button>
            )}
            <button
              className={previous ? "" : "dc-end"}
              aria-label="Close preferences"
              onClick={() => {
                setConfirmation(undefined);
                setShowPrefs(false);
              }}
            >
              <X />
            </button>
          </div>
          <form
            onSubmit={(e) => {
              e.preventDefault();
              feedback(term, "more");
            }}
            className="dc-line dc-add"
          >
            <input
              value={term}
              maxLength={64}
              placeholder="Topic, phrase or intent"
              aria-label="Interest"
              onChange={(e) => setTerm(e.target.value)}
            />
            <button
              className="dc-border"
              disabled={!safeToSave || !term.trim()}
            >
              <ArrowUp />
              More
            </button>
            <button
              type="button"
              className="dc-border"
              disabled={!safeToSave || !term.trim()}
              onClick={() => feedback(term, "less")}
            >
              <ArrowDown />
              Less
            </button>
          </form>
          {(["more", "less"] as const).map(
            (side) =>
              prefs[side].length > 0 && (
                <div key={side} className="dc-line dc-tags">
                  <small>{side === "more" ? "More" : "Less"}</small>
                  {prefs[side].map((t) => (
                    <button key={t} onClick={() => feedback(t, side)}>
                      {t}
                      <X />
                    </button>
                  ))}
                </div>
              ),
          )}
          {!!suggestions.length && (
            <>
              <small>Common topics in this sample</small>
              {topicChoices(suggestions)}
            </>
          )}
          <div className="dc-block">
            <h3>
              <LockKeyhole />
              Learn from my X posts
            </h3>
            <small>
              Scan up to 5,000 private imports for recurring topics on this
              device. Only the topics you choose will affect your feed.
            </small>
            {scan ? (
              <>
                <small>
                  {scan.count.toLocaleString()} posts scanned{" "}
                  {scan.partial ? "· limited sample" : ""}
                  {!scan.topics.length && " · No recurring topic found"}
                </small>
                {topicChoices(scan.topics)}
                <button onClick={() => setScan(undefined)}>
                  Dismiss suggestions
                </button>
              </>
            ) : (
              <button
                className="dc-border"
                disabled={scanning}
                onClick={() => void scanArchive()}
              >
                {scanning ? "Reading local archive…" : "Suggest interests"}
              </button>
            )}
            <label className="dc-line">
              <input
                type="checkbox"
                disabled={!safeToSave}
                checked={prefs.learn}
                onChange={(e) => save({ ...prefs, learn: e.target.checked })}
              />
              Learn from private Discover saves
            </label>
            <small>
              Related posts in this sample get a small boost. It halves each
              week and expires after 28 days. Saves remember IDs and dates,
              without copying the post.
            </small>
          </div>
          <div className="dc-block">
            <div className="dc-line">
              <h3>
                <Sparkles />
                Draft with Vibe
              </h3>
              <button className="dc-end" onClick={configure}>
                Choose model <ArrowRight />
              </button>
            </div>
            {provider && (
              <small>
                Only the instruction below will be sent to {nameOf(provider)}.{" "}
                {isLoopback(provider)
                  ? ""
                  : "This provider may run off device."}
              </small>
            )}
            <textarea
              rows={2}
              aria-label="Feed instruction"
              maxLength={1000}
              value={prompt}
              onChange={(e) => {
                setPrompt(e.target.value);
                setDraft(undefined);
              }}
              placeholder="More firsthand stories about community housing, fewer promotions…"
            />
            <button
              className="dc-border"
              disabled={!provider || !!work || !prompt.trim() || !safeToSave}
              onClick={() => void model()}
            >
              {work === "draft" ? "Drafting…" : "Preview changes"}
            </button>
          </div>
          {source === "community" && (
            <div className="dc-block">
              <h3>Community Archive cache</h3>
              <small>
                MDT saves public posts as .mdt files on this device. Clearing
                the cache removes all cached pages from this profile and clears
                these results. Your interests and private saves stay here.
              </small>
              {cacheCleared ? (
                <small role="status">Community Archive cache cleared.</small>
              ) : confirmation === "cache" ? (
                <div className="dc-line">
                  <button onClick={() => setConfirmation(undefined)}>
                    Cancel
                  </button>
                  <button
                    className="dc-warn"
                    disabled={pending}
                    onClick={() => void clearCommunityCache()}
                  >
                    Clear Community Archive cache
                  </button>
                </div>
              ) : (
                <button
                  className="dc-border"
                  disabled={pending}
                  onClick={() => setConfirmation("cache")}
                >
                  Clear cache…
                </button>
              )}
            </div>
          )}
          <div className="dc-line dc-block">
            <small>Discover settings and labels stay in this profile.</small>
            {confirmation === "settings" ? (
              <>
                <button onClick={() => setConfirmation(undefined)}>
                  Cancel
                </button>
                <button className="dc-warn" onClick={() => void clear()}>
                  Clear preferences, saves and labels
                </button>
              </>
            ) : (
              <button
                className="dc-end"
                onClick={() => setConfirmation("settings")}
              >
                Reset…
              </button>
            )}
          </div>
        </div>
      )}
      {draft && (
        <div className="dc-banner">
          <strong>Previewing suggested changes</strong>
          {scan && source === "likes" && (
            <small>
              {scan.count.toLocaleString()} authored posts scanned locally
            </small>
          )}
          <p>
            More · {draft.more.join(", ") || "None"}
            <br />
            Less · {draft.less.join(", ") || "None"}
          </p>
          <div className="dc-line">
            <button className="dc-primary" onClick={() => save(rules)}>
              Apply
            </button>
            <button onClick={() => setDraft(undefined)}>Discard</button>
          </div>
        </div>
      )}
      <div className="dc-line dc-nav" aria-label="Discover views">
        {filteredViews.map(([key, title]) => (
          <button
            key={key}
            aria-pressed={view === key}
            onClick={() => {
              setView(key as View);
              setFilter("");
              setLimit(24);
              setExplain("");
              if (key === "surprise") setSeed(Date.now());
            }}
          >
            {key === "surprise" && <Shuffle />}
            {title}
          </button>
        ))}
      </div>
      {started && (
        <div className="dc-line dc-tools">
          {view !== "people" && (
            <select
              value={filter}
              onChange={(e) => setFilter(e.target.value)}
              aria-label="Filter by intent"
            >
              <option value="">All intents</option>
              {intents.map((t) => (
                <option key={t} value={t}>
                  {t}
                </option>
              ))}
            </select>
          )}
          <small>
            {warm}
            {query && " · “" + query + "”"}
          </small>
          {view === "surprise" && (
            <button className="dc-end" onClick={() => setSeed(Date.now())}>
              <RefreshCw />
              Again
            </button>
          )}
        </div>
      )}
      {view === "people" && !!result.people.length && (
        <small>
          Two matching posts from separate conversations.{" "}
          {source === "community"
            ? "Archive suggestions do not check your X follows."
            : ""}
        </small>
      )}
      {started && view === "people"
        ? result.people.slice(0, limit).map((group) => (
            <div className="dc-person" key={group.author}>
              <div className="dc-line">
                <Seal id={group.author} />
                <strong>{group.name}</strong>
              </div>
              {group.posts.map((item) => postRow(item, true))}
            </div>
          ))
        : visible.slice(0, limit).map((item) => postRow(item))}
      {showEmpty && !pending && !error && (
        <div className="dc-empty">
          <Compass size={26} />
          <h2>
            {!started
              ? "Choose what to bring in"
              : filter || query
                ? "No matches in this sample"
                : view === "people"
                  ? "No introductions yet"
                  : view === "around"
                    ? "No shared conversations yet"
                    : source === "archive"
                      ? "No private X imports here"
                      : source === "likes"
                        ? "No test sample here"
                        : "No new writers in this sample"}
          </h2>
          <p>
            {!started
              ? "Search explicitly or load a recent sample. The feed is ranked here on your device."
              : filter
                ? "Choose another intent or clear this filter."
                : view === "people"
                  ? "Look for writers with two relevant posts in separate threads. Choose an interest or load more posts."
                  : view === "around"
                    ? "When someone you follow replies to or quotes an unfamiliar writer, both posts must be present here."
                    : source === "likes"
                      ? "This local testing source needs a prepared sample of liked tweets."
                      : source === "archive"
                        ? "Import a Twitter ZIP in your profile to try this view."
                        : "Try another source or check Latest to include posts from people you follow."}
          </p>
          {source === "local" && (
            <div className="dc-line">
              <button
                className="dc-border"
                onClick={() => changeSource("archive")}
              >
                My X posts
              </button>
              <button
                className="dc-primary"
                onClick={() => changeSource("network")}
              >
                Browse MDT <ArrowRight />
              </button>
            </div>
          )}
        </div>
      )}
      {started && (
        <div className="dc-line dc-bottom">
          {(view === "people" ? result.people.length : visible.length) >
          limit ? (
            <button
              className="dc-border"
              onClick={() => setLimit((n) => n + 24)}
            >
              Show more
            </button>
          ) : (
            page.next && (
              <button
                className="dc-border"
                disabled={pending || page.posts.length >= 5000}
                onClick={() => void search(source, query, "append")}
              >
                {pending
                  ? "Loading…"
                  : page.posts.length >= 5000
                    ? "Sample limit reached"
                    : external
                      ? "Request next page"
                      : "Load older posts"}
              </button>
            )
          )}
        </div>
      )}
    </div>
  );
}
