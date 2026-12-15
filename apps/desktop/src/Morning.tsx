import type { Message, Snapshot } from "./vibe-client";
import Markdown from "react-markdown";
import {
  Sparkles,
  SlidersHorizontal,
  Code2,
  ArrowUp,
  ArrowDown,
  RotateCcw,
  MessageCircle,
  Plus,
  X,
  Minus,
  Hash,
  CornerDownRight,
  Square,
  ListOrdered,
  Users,
  Layers,
  History,
} from "lucide-react";

import { invoke } from "@tauri-apps/api/core";
import { useRef, useEffect, useState } from "react";
import { Button } from "./components/ui";
import { Sheet } from "./FeedTools";
import "./morning.css";

export type Entry = {
  id: string;
  group: number;
  score: number;
  reasons: string[];
};
export type Edition = {
  first: string[];
  entries: Entry[];
  updated: number;
  generation: string;
};
export type Recipe = {
  plan: string;
  previous: string | null;
  revision: string;
};
export type Proposal = { base: Recipe; plan: string };
type Comparison = {
  current: Entry[];
  proposed: Entry[];
  titles: Record<string, string>;
  evaluated: number;
};

export function explain(entry: Entry) {
  return [
    entry.score + " points",
    ...entry.reasons.map((reason) =>
      reason.replace(/^reciprocal /, "You’ve exchanged replies "),
    ),
    "Newest first on ties",
  ].join(" · ");
}

export function feedPrompt(recipe: Recipe) {
  return `Modify Morning. Its current JSON-compatible EDN plan is ${recipe.plan}.
Only for supported edits, return one complete replacement vector in a fenced mdt-feed block, then briefly explain changes. Shape: [1,"following",window,steps]. Window 1–1000. Up to 16 ["boost",signal,integer] steps (-100 to 100); signal is "reply", "reciprocal" (any post by someone you have exchanged public replies with in both directions), or a lowercase, fully qualified MDT tag like "crs.land/o/music" without #. Optional ["per-author",n], then mandatory ["take",n]. Limits 1–100 per group. Score starts at zero, newest first on ties. For questions and unsupported requests, answer in plain language without a feed block. Never invent operations. Do not generate HTML.`;
}

export function pretty(value: string) {
  try {
    return JSON.stringify(JSON.parse(value), null, 2);
  } catch {
    return value;
  }
}

type Step = ["boost", string, number] | ["per-author" | "take", number];
type Plan = [1, "following", number, Step[]];

function parse(text: string): Plan | undefined {
  try {
    const p = JSON.parse(text);
    if (
      Array.isArray(p) &&
      p.length === 4 &&
      p[0] === 1 &&
      p[1] === "following" &&
      typeof p[2] === "number" &&
      Array.isArray(p[3]) &&
      p[3].length <= 18 &&
      p[3].every(
        (r: unknown) =>
          Array.isArray(r) &&
          (r[0] === "boost"
            ? r.length === 3 &&
              typeof r[1] === "string" &&
              typeof r[2] === "number"
            : r.length === 2 &&
              ["per-author", "take"].includes(r[0]) &&
              typeof r[1] === "number"),
      )
    )
      return p as Plan;
  } catch {
    /* Keep the raw source editable. */
  }
}
function Dawn() {
  return (
    <svg aria-hidden="true" viewBox="0 0 100 88" className="mf-art">
      <defs>
        <linearGradient id="morningSky" x2="0" y2="1">
          <stop stopColor="#514589" />
          <stop offset=".38" stopColor="#bd7190" />
          <stop offset=".65" stopColor="#ffb078" />
          <stop offset="1" stopColor="#773e71" />
        </linearGradient>
        <radialGradient id="morningGlow">
          <stop stopColor="#fff1a0" stopOpacity=".8" />
          <stop offset="1" stopColor="#ff9c59" stopOpacity="0" />
        </radialGradient>
      </defs>
      <path fill="url(#morningSky)" d="M0 0h100v88H0z" />
      <circle fill="url(#morningGlow)" cx="62" cy="47" r="46" />
      <g fill="#fff7da">
        <circle cx="62" cy="47" r="14" />
        <circle cx="21" cy="19" r="1" />
        <circle cx="80" cy="13" r=".8" />
        <circle cx="40" cy="10" r=".6" />
      </g>
      <path fill="#a65e79" d="M0 53Q30 38 54 54T100 40V62H0Z" />
      <path fill="#6b4977" d="M0 43Q20 42 40 57Q63 49 76 48T100 37V62H0Z" />
      <path fill="#403764" d="M0 52Q23 49 54 60Q75 57 100 48V64H0Z" />
      <path fill="#ee927a" d="M0 61H100V84H0Z" />
      <path
        stroke="#ffdb9e"
        strokeWidth="1.4"
        d="M47 62H77M51 65H69M56 68H74M45 71H64M54 74H62"
      />
      <path
        fill="#292644"
        d="M0 58Q33 61 48 67L26 70L62 78Q72 72 100 66V88H0Z"
      />
    </svg>
  );
}
const signed = (n: number) => (n > 0 ? "+" + n : String(n));
function summary(p: Plan) {
  const boosts = p[3]
    .filter((r): r is ["boost", string, number] => r[0] === "boost" && !!r[2])
    .sort((a, b) => b[2] - a[2])
    .map(
      ([, signal, n]) =>
        (signal === "reply"
          ? "Replies"
          : signal === "reciprocal"
            ? "People you’ve exchanged replies with"
            : "#" + signal) +
        " (" +
        signed(n) +
        ")",
    );
  const cap = p[3].find((r) => r[0] === "per-author")?.[1],
    take = p[3].find((r) => r[0] === "take")?.[1];
  if (!take) return "Add a group size to complete this feed.";
  return (
    (boosts.length ? boosts.join(" · ") + ". " : "Newest first. ") +
    take +
    " per group" +
    (cap ? ", up to " + cap + " per author" : "") +
    "."
  );
}
function Stepper({
  label,
  n,
  update,
  min,
  max,
  points = false,
}: {
  label: string;
  n: number;
  update: (n: number) => void;
  min: number;
  max: number;
  points?: boolean;
}) {
  return (
    <div
      className="mf-step"
      data-tone={points ? (n > 0 ? "up" : n < 0 ? "down" : "") : ""}
    >
      <button
        aria-label={"Decrease " + label}
        title={"Decrease " + label}
        disabled={n <= min}
        onClick={() => update(n - 1)}
      >
        <Minus />
      </button>
      <label>
        {points && n > 0 && <span>+</span>}
        <input
          type="number"
          min={min}
          max={max}
          aria-label={label}
          value={n}
          onFocus={(e) => e.target.select()}
          onChange={(e) => update(Number(e.target.value))}
        />
      </label>
      <button
        aria-label={"Increase " + label}
        title={"Increase " + label}
        disabled={n >= max}
        onClick={() => update(n + 1)}
      >
        <Plus />
      </button>
    </div>
  );
}
function Rules({ plan, edit }: { plan: Plan; edit: (s: string) => void }) {
  const steps = plan[3];
  const change = (fn: () => void) => {
    fn();
    edit(JSON.stringify(plan));
  };
  const remove = (i: number) => (
    <button
      className="mf-remove"
      title="Remove rule"
      aria-label={"Remove rule " + (i + 1)}
      onClick={() => change(() => steps.splice(i, 1))}
    >
      <X />
    </button>
  );
  return (
    <>
      <div className="mf-section">
        Ranking <span>Higher scores appear first</span>
      </div>
      <datalist id="morning-signals">
        <option value="reply">Replies</option>
        <option value="reciprocal">
          People you’ve exchanged public replies with
        </option>
      </datalist>
      {steps.map(
        (r, i) =>
          r[0] === "boost" && (
            <div className="mf-line" key={i}>
              {r[1] === "reply" ? (
                <CornerDownRight />
              ) : r[1] === "reciprocal" ? (
                <Users />
              ) : (
                <Hash />
              )}
              <input
                className="mf-signal"
                aria-label={"Signal " + (i + 1)}
                placeholder="name.land/o/tag"
                list="morning-signals"
                title="Enter reply, reciprocal or a fully qualified tag"
                value={r[1]}
                onChange={(e) =>
                  change(() => (r[1] = e.target.value.replace(/^#/, "")))
                }
              />
              <Stepper
                points
                n={r[2]}
                label={"Points " + (i + 1)}
                min={-100}
                max={100}
                update={(n) => change(() => (r[2] = n))}
              />
              {remove(i)}
            </div>
          ),
      )}
      <button
        className="mf-link"
        disabled={steps.filter((r) => r[0] === "boost").length >= 16}
        onClick={() =>
          change(() =>
            steps.splice(
              steps.findIndex((r) => r[0] !== "boost"),
              0,
              ["boost", "", 1],
            ),
          )
        }
      >
        <Plus />
        Add signal
      </button>
      <div className="mf-section">
        Selection <span>Newest first on ties</span>
      </div>
      <div className="mf-line">
        <History />
        <span>Recent posts</span>
        <Stepper
          label="Recent posts"
          n={plan[2]}
          min={1}
          max={1000}
          update={(n) => change(() => (plan[2] = n))}
        />
        <i />
      </div>
      {steps.map(
        (r, i) =>
          r[0] !== "boost" && (
            <div key={i} className="mf-line">
              {r[0] === "take" ? <Layers /> : <Users />}
              <span>{r[0] === "take" ? "Posts per group" : "Per author"}</span>
              <Stepper
                label={r[0]}
                min={1}
                max={100}
                n={r[1]}
                update={(n) => change(() => (r[1] = n))}
              />
              {r[0] === "per-author" ? remove(i) : <i />}
            </div>
          ),
      )}
      {!steps.some((r) => r[0] === "per-author") && (
        <button
          className="mf-link"
          onClick={() => change(() => steps.splice(-1, 0, ["per-author", 2]))}
        >
          <Plus />
          Add author limit
        </button>
      )}
    </>
  );
}
function Source({
  plan,
  text,
  edit,
}: {
  plan?: Plan;
  text: string;
  edit: (s: string) => void;
}) {
  return (
    <>
      {plan && (
        <>
          <div className="mf-section">
            Clojure <span>Generated from your rules</span>
          </div>
          <pre>
            <b>(-&gt;&gt;</b> (feed/following {plan[2]})
            {plan[3].map((s, i) => (
              <span key={i}>
                {"\n     ("}
                <b>feed/{s[0] === "take" ? "take-first" : s[0]}</b>{" "}
                {s
                  .slice(1)
                  .map((x) => JSON.stringify(x))
                  .join(" ")}
                )
              </span>
            ))}
            )
          </pre>
        </>
      )}
      <div className="mf-section">
        EDN <span>Editable · JSON syntax</span>
      </div>
      <textarea
        spellCheck={false}
        aria-label="Morning feed plan"
        value={text}
        onChange={(e) => edit(e.target.value)}
      />
    </>
  );
}
function Preview({ result, dirty }: { result: Comparison; dirty: boolean }) {
  const [mode, set] = useState("Proposed");
  const { current, proposed, titles, evaluated } = result;
  const before = new Map(current.map((e, i) => [e.id, i + 1])),
    after = new Map(proposed.map((e, i) => [e.id, i + 1]));
  const old = current.filter((e) => !e.group),
    next = proposed.filter((e) => !e.group);
  const left = old.filter((e) => !next.some((x) => x.id === e.id)),
    entered = next.filter((e) => !old.some((x) => x.id === e.id));
  const moved = next.filter(
    (e) => before.get(e.id) !== after.get(e.id) && !entered.includes(e),
  );
  const changes = [
    ...next.filter(
      (e) =>
        before.get(e.id) !== after.get(e.id) ||
        entered.includes(e) ||
        current[(before.get(e.id) ?? 0) - 1]?.score !== e.score,
    ),
    ...left,
  ];
  const view = dirty ? mode : "Current";
  const rows = view === "Current" ? old : view === "Changes" ? changes : next;
  return (
    <>
      <div className="mf-preview-title">
        <ListOrdered />
        Feed preview <small>{evaluated} eligible</small>
      </div>
      {dirty ? (
        <>
          <div className="mf-segments">
            {["Current", "Proposed", "Changes"].map((m) => (
              <button key={m} aria-pressed={view === m} onClick={() => set(m)}>
                {m}
              </button>
            ))}
          </div>
          <p className="mf-note">
            {moved.length} moved · {entered.length} entered · {left.length} left
            the first group
          </p>
        </>
      ) : (
        <p className="mf-note">
          First group · {old.length} selected from Following
        </p>
      )}
      <div className="mf-list">
        {rows.map((e, i) => {
          const out = view === "Changes" && left.includes(e),
            a = before.get(e.id),
            b = after.get(e.id),
            diff = (a ?? 0) - (b ?? 0);
          return (
            <div className="mf-post" key={e.id}>
              <div className="mf-rank">
                {out ? "–" : view === "Changes" ? b : i + 1}
              </div>
              <div>
                <div className="mf-title">
                  {titles[e.id] || "Untitled post"}
                </div>
                <small>
                  <strong
                    data-tone={e.score > 0 ? "up" : e.score < 0 ? "down" : ""}
                  >
                    {signed(e.score)} pts
                  </strong>{" "}
                  {out
                    ? "Left first group"
                    : e.reasons
                        .map((reason) =>
                          reason
                            .replace(/ ([+-]\d+)$/, "")
                            .replace(/^reply$/, "Reply")
                            .replace(
                              /^reciprocal$/,
                              "You’ve exchanged replies",
                            ),
                        )
                        .join(" · ") || "Newest first"}
                </small>
              </div>
              {view !== "Current" &&
                !out &&
                (entered.includes(e) ? (
                  <em>New</em>
                ) : (
                  diff !== 0 && (
                    <em data-tone={diff > 0 ? "up" : "down"}>
                      {diff > 0 ? <ArrowUp /> : <ArrowDown />}
                      {Math.abs(diff)}
                    </em>
                  )
                ))}
            </div>
          );
        })}
        {!rows.length && (
          <div className="mf-empty">
            {evaluated
              ? view === "Changes"
                ? "No ranking changes in this group."
                : "No posts in this group."
              : "Follow someone or publish a post to see a preview."}
          </div>
        )}
      </div>
    </>
  );
}

export function MorningEditor({
  proposal,
  close,
  applied,
  vibe,
}: {
  proposal: Proposal;
  close: () => void;
  applied: () => void;
  vibe?: () => void;
}) {
  const { base } = proposal;
  const [discard, setDiscard] = useState(false);
  const [text, setText] = useState(pretty(proposal.plan)),
    [result, setResult] = useState<Comparison>(),
    [error, setError] = useState(""),
    [saving, setSaving] = useState(false);
  const [pending, setPending] = useState(false);
  const [tab, setTab] = useState(parse(text) ? "Rules" : "Code"),
    [preview, setPreview] = useState(false);

  const [provider, setProvider] = useState(""),
    [summaryText, setSummary] = useState(""),
    [question, ask] = useState(""),
    [messages, log] = useState<Message[]>([]),
    [busy, setBusy] = useState(""),
    [failure, fail] = useState("");
  const cachedSummary = useRef(new Map<string, string>());
  const job = useRef(""),
    thread = useRef<HTMLDivElement>(null);
  const plan = parse(text),
    dirty = pretty(base.plan) !== pretty(text);
  function stop() {
    const id = job.current;
    job.current = "";
    if (id) void invoke("vibe_cancel", { id }).catch(() => {});
    setBusy("");
  }
  function edit(s: string) {
    stop();
    setDiscard(false);
    setSummary(cachedSummary.current.get(pretty(s)) ?? "");
    fail("");
    setError("");
    if (text !== s) setPending(true);
    setText(s);
    if (!parse(s)) setTab("Code");
  }
  useEffect(() => {
    let active = true;
    const timer = setTimeout(
      () =>
        invoke<Comparison>("morning_compare", {
          base: base.revision,
          plan: text,
        })
          .then((v) => {
            if (active) {
              setResult(v);
              setPending(false);
            }
          })
          .catch((e) => {
            if (active) {
              setPending(false);
              setResult(undefined);
              setError(String(e));
            }
          }),
      180,
    );
    return () => {
      active = false;
      clearTimeout(timer);
    };
  }, [text, base.revision]);
  useEffect(() => {
    let active = true;
    void invoke<Snapshot>("vibe_snapshot")
      .then((v) => {
        if (!active) return;
        const c = v?.config;
        if (
          c &&
          (c.provider === "claude" || c.provider === "codex") &&
          (c.cli_path ||
            v[c.provider === "claude" ? "claude_path" : "codex_path"])
        ) {
          setProvider(c.provider === "claude" ? "Claude" : "Codex");
        }
      })
      .catch(() => {});
    return () => {
      active = false;
      stop();
    };
  }, []);
  useEffect(() => {
    if (tab === "Chat")
      thread.current?.scrollTo(0, thread.current.scrollHeight);
  }, [messages, tab, busy]);
  async function request(q = "") {
    if (pending || !result || saving || !provider || busy === "chat") return;
    stop();
    const id = crypto.randomUUID();
    job.current = id;
    setBusy(q ? "chat" : "summary");
    fail("");
    const history: Message[] = q
      ? [...messages, { role: "user" as const, content: q }]
      : [];
    if (q) {
      log(history);
      ask("");
      setTab("Chat");
    }
    const prompt = q
      ? feedPrompt({ ...base, plan: text }) +
        "\nUse this latest draft as the source of truth. For questions or unsupported edits respond only in plain text. Preserve unrelated rules. Keep the explanation under 35 words.\n" +
        q
      : "Describe this Morning feed in at most 32 words of plain English. No code or heading. Source is Following, window is candidates per batch. Boosts add points, ties newest first. Per-author cap resets each group. Explain strongest preferences and group limits. Do not imply filtering. Plan: " +
        text;
    try {
      const answer = await invoke<string>("morning_chat", {
        id,
        messages: [
          ...history.slice(0, -1).slice(-12),
          { role: "user", content: prompt },
        ],
      });
      if (job.current !== id) return;
      if (!q) {
        cachedSummary.current.set(pretty(text), answer.trim());
        setSummary(answer.trim());
        return;
      }
      const block = answer.match(/```mdt-feed\s*([\s\S]*?)```/i);
      const draft = block?.[1].trim();
      const changed = !!draft && pretty(draft) !== pretty(text);
      if (changed) {
        const check = await invoke<Comparison>("morning_compare", {
          base: base.revision,
          plan: draft,
        });
        if (job.current !== id) return;
        setDiscard(false);
        setSummary(cachedSummary.current.get(pretty(draft)) ?? "");
        setText(pretty(draft));
        setResult(check);
      }
      log([
        ...history,
        {
          role: "assistant",
          content:
            answer.replace(block?.[0] || "", "").trim() ||
            (changed
              ? "Draft updated. Review the preview before applying."
              : "Your draft is unchanged."),
        },
      ]);
    } catch (e) {
      if (job.current === id) {
        fail(String(e));
        if (q) {
          log(messages);
          ask(q);
        }
      }
    } finally {
      if (job.current === id) {
        job.current = "";
        setBusy("");
      }
    }
  }
  async function apply() {
    if (pending || !dirty || !result || saving) return;
    stop();
    setSaving(true);
    try {
      await invoke("morning_apply", { base: base.revision, plan: text });
      applied();
    } catch (e) {
      setError(String(e));
      setSaving(false);
    }
  }
  function exit() {
    if (saving) return;
    if (dirty) {
      setDiscard(true);
      return;
    }
    close();
  }
  return (
    <Sheet
      title="Customize Morning"
      close={exit}
      actionSlot={
        <span className="mf-status" data-draft={dirty}>
          {dirty ? "Draft" : "Active"}
        </span>
      }
    >
      <div className="morning-editor" data-preview={preview}>
        <div className="mf-mobile mf-segments">
          <button aria-pressed={!preview} onClick={() => setPreview(false)}>
            Edit
          </button>
          <button aria-pressed={preview} onClick={() => setPreview(true)}>
            Preview
          </button>
        </div>
        <div className="mf-main">
          <div className="mf-intro">
            <Dawn />
            <div>
              <div className="mf-kicker">
                {summaryText ? (
                  <>
                    <Sparkles />
                    {provider} summary
                  </>
                ) : busy === "summary" ? (
                  "Summarizing with " + provider + "…"
                ) : (
                  "Following · " + (plan?.[2] ?? "—") + " recent posts"
                )}
              </div>
              <p>
                {summaryText ||
                  (plan
                    ? summary(plan)
                    : "Edit the source to restore your rules.")}
              </p>
            </div>
            {provider && (
              <button
                title={
                  "Summarize these rules with " +
                  provider +
                  " · Posts stay on this device"
                }
                disabled={pending || !!busy || !result || saving}
                aria-label="Summarize rules"
                onClick={() => request()}
              >
                <Sparkles />
              </button>
            )}
          </div>
          <div className="mf-tabs">
            {["Rules", "Chat", "Code"].map((name, i) => (
              <button
                key={name}
                aria-pressed={tab === name}
                onClick={() => setTab(name)}
              >
                {[<SlidersHorizontal />, <MessageCircle />, <Code2 />][i]}
                {name}
              </button>
            ))}
          </div>
          <fieldset disabled={saving} className="mf-body" key={tab}>
            {tab === "Rules" ? (
              plan ? (
                <Rules plan={plan} edit={edit} />
              ) : (
                <button onClick={() => setTab("Code")}>
                  Fix source in Code
                </button>
              )
            ) : tab === "Code" ? (
              <Source plan={plan} text={text} edit={edit} />
            ) : (
              <div className="mf-chat" ref={thread} role="log">
                {!messages.length && (
                  <>
                    <h3>What would you like to see?</h3>
                    <p>
                      {provider
                        ? "Only your rules and this conversation go to " +
                          provider +
                          ". Posts stay on this device."
                        : "Choose Claude or Codex in Vibe to chat with your feed."}
                    </p>
                    {provider &&
                      [
                        "Prioritize people I’ve exchanged replies with",
                        "Show fewer replies",
                        "Limit each author to one post per group",
                        "How does scoring work?",
                      ].map((q) => (
                        <button
                          key={q}
                          disabled={pending || !result || !!busy}
                          onClick={() => request(q)}
                        >
                          {q}
                        </button>
                      ))}
                  </>
                )}
                {messages.map((m, i) => (
                  <div key={i} data-role={m.role}>
                    <b>{m.role === "user" ? "You" : provider}</b>
                    {m.role === "user" ? (
                      m.content
                    ) : (
                      <Markdown
                        allowedElements={[
                          "p",
                          "ul",
                          "ol",
                          "li",
                          "strong",
                          "em",
                          "code",
                          "br",
                        ]}
                        unwrapDisallowed
                      >
                        {m.content}
                      </Markdown>
                    )}
                  </div>
                ))}
                {busy === "chat" && <p role="status">Thinking…</p>}
              </div>
            )}
          </fieldset>
          {failure && (
            <div className="mf-failure" role="alert">
              {failure}
            </div>
          )}
          {provider ? (
            <form
              className="mf-composer"
              onSubmit={(e) => {
                e.preventDefault();
                if (question.trim()) void request(question.trim());
              }}
            >
              <Sparkles />
              <input
                aria-label="Ask about Morning"
                placeholder={"Ask " + provider + " to change your feed…"}
                value={question}
                onChange={(e) => ask(e.target.value)}
                disabled={saving || busy === "chat"}
              />
              {busy === "chat" ? (
                <button type="button" aria-label="Stop response" onClick={stop}>
                  <Square />
                </button>
              ) : (
                <button
                  aria-label="Send message"
                  disabled={pending || !result || !question.trim() || saving}
                >
                  <ArrowUp />
                </button>
              )}
            </form>
          ) : (
            vibe &&
            !dirty && (
              <button className="mf-vibe" onClick={vibe}>
                <Sparkles />
                Edit in Vibe
              </button>
            )
          )}
        </div>
        <div
          className="morning-results"
          aria-busy={pending}
          aria-label="Feed preview"
          key={dirty ? "draft" : "saved"}
        >
          {result ? (
            <Preview result={result} dirty={dirty} />
          ) : (
            <div className="mf-empty">
              {error
                ? "Check your rules to preview this draft."
                : "Comparing posts…"}
            </div>
          )}
        </div>
        <footer>
          {discard ? (
            <>
              <strong>Discard draft?</strong>
              <button onClick={() => setDiscard(false)}>Keep editing</button>
              <button onClick={close}>Discard</button>
            </>
          ) : (
            <>
              {base.previous && (
                <button
                  title="Preview the previous saved version"
                  disabled={saving}
                  onClick={() => edit(pretty(base.previous!))}
                >
                  <RotateCcw />
                  Preview undo
                </button>
              )}
              {dirty && (
                <button
                  disabled={saving}
                  onClick={() => edit(pretty(base.plan))}
                >
                  Reset
                </button>
              )}
              <span data-error={!!error} role="status">
                {error ||
                  (!dirty
                    ? "No changes"
                    : result && !pending
                      ? "Preview only"
                      : "Checking…")}
              </span>
              <Button
                className="mf-apply"
                disabled={
                  pending ||
                  !result ||
                  !!error ||
                  !dirty ||
                  saving ||
                  busy === "chat"
                }
                onClick={apply}
              >
                {saving ? "Saving…" : "Apply changes"}
              </Button>
            </>
          )}
        </footer>
      </div>
    </Sheet>
  );
}
