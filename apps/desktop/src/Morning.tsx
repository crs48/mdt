import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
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
    ...entry.reasons,
    "Newest first on ties",
  ].join(" · ");
}

export function feedPrompt(recipe: Recipe) {
  return `Modify Morning. Its current JSON-compatible EDN plan is ${recipe.plan}.
Return one complete replacement vector in a fenced mdt-feed block, then briefly explain changes. Shape: [1,"following",window,steps]. Window 1–1000. Up to 16 ["boost",signal,integer] steps (-100 to 100); signal is "reply" or a lowercase, fully qualified MDT tag like "crs.land/o/music" without #. Optional ["per-author",n], then mandatory ["take",n]. Limits 1–100 per group. Score starts at zero, newest first on ties. If unsupported, explain the limitation without inventing operations. Do not generate HTML.`;
}

function pretty(value: string) {
  try {
    return JSON.stringify(JSON.parse(value), null, 2);
  } catch {
    return value;
  }
}

type Step = ["boost", string, number] | ["per-author" | "take", number];
type Plan = [1, "following", number, Step[]];

function Controls({
  text,
  edit,
}: {
  text: string;
  edit: (value: string) => void;
}) {
  let plan: Plan;
  try {
    plan = JSON.parse(text);
    if (
      !Array.isArray(plan) ||
      plan.length !== 4 ||
      plan[0] !== 1 ||
      plan[1] !== "following" ||
      typeof plan[2] !== "number" ||
      !Array.isArray(plan[3]) ||
      plan[3].length > 18 ||
      !plan[3].every(
        (row) =>
          Array.isArray(row) &&
          (row[0] === "boost"
            ? typeof row[1] === "string" && typeof row[2] === "number"
            : (row[0] === "take" || row[0] === "per-author") &&
              typeof row[1] === "number"),
      )
    )
      return null;
  } catch {
    return null;
  }
  const steps = plan[3];
  function change(fn: () => void) {
    fn();
    edit(pretty(JSON.stringify(plan)));
  }
  const source =
    [
      "(->> (feed/following " + plan[2] + ")",
      ...steps.map(
        (row) =>
          "     (feed/" +
          (row[0] === "take" ? "take-first" : row[0]) +
          " " +
          row
            .slice(1)
            .map((value) => JSON.stringify(value))
            .join(" ") +
          ")",
      ),
    ].join("\n") + ")";
  return (
    <>
      <div className="morning-rules">
        <label>
          Recent posts
          <input
            aria-label="Recent posts"
            type="number"
            min="1"
            max="1000"
            value={plan[2]}
            onChange={(e) =>
              change(() => {
                plan[2] = Number(e.target.value);
              })
            }
          />
        </label>
        {steps.map((row, i) => (
          <div className="morning-rule" key={i}>
            {row[0] === "boost" ? (
              <>
                <input
                  aria-label={"Signal " + (i + 1)}
                  value={row[1]}
                  onChange={(e) =>
                    change(() => {
                      row[1] = e.target.value;
                    })
                  }
                />
                <input
                  type="number"
                  min="-100"
                  max="100"
                  aria-label={"Points " + (i + 1)}
                  value={row[2]}
                  onChange={(e) =>
                    change(() => {
                      row[2] = Number(e.target.value);
                    })
                  }
                />
              </>
            ) : (
              <label>
                {row[0] === "take" ? "Posts per group" : "Per author"}
                <input
                  aria-label={row[0]}
                  type="number"
                  min="1"
                  max="100"
                  value={row[1]}
                  onChange={(e) =>
                    change(() => {
                      row[1] = Number(e.target.value);
                    })
                  }
                />
              </label>
            )}
            {row[0] !== "take" && (
              <Button
                variant="ghost"
                aria-label={"Remove rule " + (i + 1)}
                onClick={() =>
                  change(() => {
                    steps.splice(i, 1);
                  })
                }
              >
                ×
              </Button>
            )}
          </div>
        ))}
        <div className="morning-actions">
          <Button
            variant="ghost"
            onClick={() =>
              change(() => {
                steps.unshift(["boost", "reply", 1]);
              })
            }
          >
            + Signal
          </Button>
          {!steps.some((row) => row[0] === "per-author") && (
            <Button
              variant="ghost"
              onClick={() =>
                change(() => {
                  steps.splice(-1, 0, ["per-author", 2]);
                })
              }
            >
              + Author limit
            </Button>
          )}
        </div>
      </div>
      <details>
        <summary>Clojure · generated from these rules</summary>
        <pre>{source}</pre>
      </details>
    </>
  );
}

function Changes({ result }: { result: Comparison }) {
  const [mode, setMode] = useState("Changes");
  const { current, proposed, titles } = result;
  const before = new Map(current.map((entry, index) => [entry.id, index + 1]));
  const after = new Map(proposed.map((entry, index) => [entry.id, index + 1]));
  const oldTop = current.filter((e) => e.group === 0);
  const newTop = proposed.filter((e) => e.group === 0);
  const entered = newTop.filter((e) => !oldTop.some((old) => old.id === e.id));
  const left = oldTop.filter((e) => !newTop.some((next) => next.id === e.id));
  const rows =
    mode === "Current"
      ? oldTop
      : mode === "Proposed"
        ? newTop
        : [
            ...newTop.filter(
              (e) =>
                before.get(e.id) !== after.get(e.id) || entered.includes(e),
            ),
            ...left,
          ];
  return (
    <section className="morning-results">
      <strong>
        {entered.length} entered · {left.length} left the first group
      </strong>
      <small>
        {result.evaluated} eligible posts compared · {oldTop.length} →{" "}
        {newTop.length} selected
      </small>
      <div className="morning-actions">
        {["Changes", "Current", "Proposed"].map((name) => (
          <Button
            key={name}
            variant={mode === name ? "secondary" : "ghost"}
            onClick={() => setMode(name)}
          >
            {name}
          </Button>
        ))}
      </div>
      {rows.length === 0 && (
        <p>
          {result.evaluated
            ? "No posts in this comparison."
            : "Follow someone or publish a post to try this feed."}
        </p>
      )}
      {rows.map((e) => (
        <div className="morning-change" key={e.id}>
          <strong>
            {before.get(e.id) ?? "–"} → {after.get(e.id) ?? "–"}
          </strong>
          <span>
            {titles[e.id]}
            <small>
              {mode === "Changes" && left.includes(e)
                ? "Left first group · "
                : ""}
              {mode === "Current"
                ? explain(e)
                : after.has(e.id)
                  ? explain(proposed[after.get(e.id)! - 1])
                  : "Outside proposed window"}
            </small>
          </span>
        </div>
      ))}
    </section>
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
  const [text, setText] = useState(pretty(proposal.plan));
  const [result, setResult] = useState<Comparison>();
  const [error, setError] = useState("");
  const [saving, setSaving] = useState(false);
  const [advanced, setAdvanced] = useState(false);
  function edit(value: string) {
    setResult(undefined);
    setText(value);
    setError("");
  }
  useEffect(() => {
    let active = true;
    const timer = setTimeout(() => {
      invoke<Comparison>("morning_compare", { base: base.revision, plan: text })
        .then((data) => {
          if (active) setResult(data);
        })
        .catch((e) => {
          if (active) {
            setError(String(e));
            setAdvanced(true);
          }
        });
    }, 250);
    return () => {
      active = false;
      clearTimeout(timer);
    };
  }, [text, base.revision]);
  async function apply() {
    setSaving(true);
    try {
      await invoke("morning_apply", { base: base.revision, plan: text });
      applied();
    } catch (e) {
      setError(String(e));
      setSaving(false);
    }
  }
  return (
    <Sheet title="Customize Morning" close={close}>
      <div className="morning-editor">
        <p>
          Rank recent posts from Following. Positive points move matches up,
          negative points move them down.
        </p>
        <fieldset disabled={saving}>
          <Controls text={text} edit={edit} />
        </fieldset>
        <details
          open={advanced}
          onToggle={(e) => setAdvanced(e.currentTarget.open)}
        >
          <summary>Advanced · edit EDN with JSON commas</summary>
          <label>
            <textarea
              aria-label="Morning feed plan"
              spellCheck={false}
              disabled={saving}
              value={text}
              onChange={(e) => edit(e.target.value)}
            />
          </label>
        </details>
        <small>
          Boost “reply” or a full tag like “crs.land/o/music”. The author limit
          resets for each group.
        </small>
        <details>
          <summary>Current plan</summary>
          <pre>{pretty(base.plan)}</pre>
        </details>
        {error && <p role="alert">{error}</p>}
        <div className="morning-actions">
          <Button
            disabled={!result || saving || pretty(base.plan) === pretty(text)}
            onClick={apply}
          >
            Apply changes
          </Button>
          {base.previous && (
            <Button
              variant="secondary"
              disabled={saving}
              onClick={() => edit(pretty(base.previous!))}
            >
              Preview undo
            </Button>
          )}
          {vibe && (
            <Button variant="ghost" onClick={vibe}>
              Edit in Vibe
            </Button>
          )}
        </div>
        {result && <Changes result={result} />}
      </div>
    </Sheet>
  );
}
