import { useEffect, useRef, useState } from "react";
import {
  ArrowRight,
  ArrowUpRight,
  ChevronRight,
  Copy,
  EyeOff,
  LockKeyhole,
  Pencil,
  RefreshCw,
  Undo2,
} from "lucide-react";
import { Button } from "./components/ui";
import { timeLabel } from "./FeedTools";
import { plain } from "./relations";
import type { Post } from "./types";
import {
  interestComparison,
  interestPost,
  privateInterests,
  topicKey,
  type Group,
  type InterestAction,
  type InterestComparison,
  type PrivateInterests,
  type Topic,
} from "./interests";
import "./interests.css";

const kinds: Record<string, string> = {
  post: "Post",
  question: "Question",
  answer: "Answer",
  reply: "Reply",
  like: "Liked",
  bookmark: "Bookmarked",
  replied_to: "Replied to",
  read: "Read",
  repost: "Reposted",
};
const sections = {
  expressed: "Expressed",
  engaged: "Engaged",
  hidden: "Hidden",
};

type Open = (post: Post) => void;
type Review = (labels: string[]) => void;

function Sources({ topic, open }: { topic: Topic; open: Open }) {
  const [pending, setPending] = useState("");
  const [error, setError] = useState("");
  const [more, setMore] = useState(false);
  const [excerpts, setExcerpts] = useState<Record<string, string>>({});
  const evidence = more ? topic.evidence : topic.evidence.slice(0, 3);
  const ids = [...new Set(evidence.map((e) => e.id))];
  // Fetch a few short excerpts only when a topic is expanded. Opening the
  // conversation rechecks that the post is still available.
  useEffect(() => {
    let active = true;
    for (const id of ids) {
      interestPost(id)
        .then((post) => {
          const text = plain(post).slice(0, 240);
          if (active) setExcerpts((prev) => ({ ...prev, [id]: text }));
        })
        .catch(() => {
          // Keep a link when the preview can't be shown.
        });
    }
    return () => {
      active = false;
    };
  }, [ids.join(",")]);
  const alive = useRef(true);
  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
    };
  }, []);
  async function show(id: string) {
    setPending(id);
    setError("");
    try {
      const p = await interestPost(id);
      if (alive.current) open(p);
    } catch {
      setError(
        "This post is unavailable. Refresh your interests to update the list.",
      );
    } finally {
      setPending("");
    }
  }
  return (
    <div className="interest-sources">
      {evidence.map(({ id, kind, at }) => (
        <button
          className="interest-source"
          key={kind + id}
          disabled={!!pending}
          title={id}
          onClick={() => show(id)}
        >
          <span>
            {kinds[kind] ?? kind}
            {!!at && " · " + timeLabel(at)} <ArrowUpRight />
          </span>
          <span>
            {pending === id ? "Opening…" : excerpts[id] || id.slice(0, 8)}
          </span>
        </button>
      ))}
      {topic.evidence.length > 3 && (
        <button className="profile-link" onClick={() => setMore(!more)}>
          {more
            ? "Show fewer sources"
            : "Show all " + topic.evidence.length + " sources"}
        </button>
      )}
      {error && <p role="alert">{error}</p>}
    </div>
  );
}

function InterestDetails({
  topic,
  group,
  change,
  open,
  review,
  eligibility,
}: {
  topic: Topic;
  group: Group;
  change: (action: InterestAction) => Promise<boolean>;
  open: Open;
  review: Review;
  eligibility: string;
}) {
  const [rename, setRename] = useState(false);
  const [name, setName] = useState(topic.label);
  const amended = topic.original !== topic.label;
  const edit = (label: string | null, hidden = false) =>
    change({ type: "edit", group, key: topic.key, label, hidden });
  return (
    <div className="interest-detail">
      {amended && <p>Originally suggested as “{topic.original}”</p>}
      <p>
        {topic.recent} in the last 30 days · {topic.previous} in the previous 30
      </p>
      <Sources topic={topic} open={open} />
      {rename ? (
        <form
          onSubmit={async (e) => {
            e.preventDefault();
            if (
              await edit(name.trim() === topic.original ? null : name.trim())
            ) {
              setRename(false);
            }
          }}
        >
          <input
            aria-label="Interest name"
            value={name}
            maxLength={32}
            autoFocus
            onChange={(e) => setName(e.target.value)}
          />
          <Button
            type="submit"
            variant="primary"
            disabled={!name.trim() || name.includes(",")}
          >
            Save name
          </Button>
          <Button type="button" onClick={() => setRename(false)}>
            Cancel
          </Button>
          {name.includes(",") && <p>Use one name without commas.</p>}
        </form>
      ) : (
        <div className="interest-tools">
          <button
            onClick={() => {
              setName(topic.label);
              setRename(true);
            }}
          >
            <Pencil /> Rename
          </button>
          {amended && <button onClick={() => edit(null)}>Reset name</button>}
          <button onClick={() => edit(amended ? topic.label : null, true)}>
            <EyeOff /> Hide
          </button>
          {eligibility ? (
            <span>{eligibility}</span>
          ) : (
            <button
              className="profile-link"
              onClick={() => review([topic.label])}
            >
              Review on profile <ArrowRight />
            </button>
          )}
        </div>
      )}
    </div>
  );
}

export function InterestStudio({
  bookmarks,
  open,
  review,
  canEdit,
}: {
  bookmarks: string[];
  open: Open;
  review: Review;
  canEdit: boolean;
}) {
  const [data, setData] = useState<PrivateInterests>();
  const [busy, setBusy] = useState(true);
  const [error, fail] = useState("");
  const [copied, setCopied] = useState(false);
  const [confirm, setConfirm] = useState(false);
  const [section, select] = useState<keyof typeof sections>("expressed");
  const [expanded, expand] = useState("");
  const [selected, choose] = useState<string[]>([]);
  const request = useRef(0);
  async function load(action: InterestAction | null = null) {
    const id = ++request.current;
    setBusy(true);
    setCopied(false);
    fail("");
    try {
      const result = await privateInterests(bookmarks, action);
      window.dispatchEvent(
        new CustomEvent("mdt-interest-tracking", { detail: result.tracking }),
      );
      if (id !== request.current) return false;
      setData(result);
      setConfirm(false);
      if (action?.type === "edit" && action.hidden) {
        expand("");
        choose((previous) =>
          previous.filter((id) => id !== action.group + ":" + action.key),
        );
      }
      return true;
    } catch (e) {
      if (id === request.current) fail(String(e));
      return false;
    } finally {
      if (id === request.current) setBusy(false);
    }
  }
  // A refreshed snapshot can allocate a new array for the same bookmarks.
  useEffect(() => {
    void load();
    return () => {
      request.current++;
    };
  }, [JSON.stringify(bookmarks)]);
  async function copy() {
    try {
      await navigator.clipboard.writeText(JSON.stringify(data, null, 2));
      setCopied(true);
    } catch {
      fail("Couldn’t copy the private data. Check clipboard permissions.");
    }
  }
  const declared = new Set(data?.declared.map(topicKey));
  const remaining = 8 - declared.size;
  function unavailable(label: string) {
    if (declared.has(topicKey(label))) return "On your public profile";
    if (!remaining) return "All 8 profile spots are in use";
    if (!canEdit) return "Profile unavailable";
    if (label.includes(",") || [...label].length > 32)
      return "Rename before adding to your profile";
    return "";
  }
  const all = (["expressed", "engaged"] as const).flatMap((group) =>
    (data?.[group] ?? []).map((topic) => ({
      id: group + ":" + topic.key,
      group,
      topic,
    })),
  );
  const rows = all.filter(({ group, topic }) =>
    topic.hidden ? section === "hidden" : group === section,
  );
  const chosen = all.filter(
    ({ id, topic }) =>
      selected.includes(id) && !topic.hidden && !unavailable(topic.label),
  );
  const labels = Array.from(
    new Map(
      chosen.map(({ topic }) => [topicKey(topic.label), topic.label]),
    ).values(),
  );
  const maxActivity = Math.max(
    1,
    ...rows.map(({ topic }) => Math.max(topic.recent, topic.previous)),
  );
  return (
    <section className="interest-studio">
      <div className="interest-tools">
        <h3>
          <LockKeyhole /> Private interests
        </h3>
        <button disabled={busy} onClick={() => load({ type: "rebuild" })}>
          <RefreshCw /> Refresh
        </button>
        <button
          disabled={!data || busy}
          onClick={copy}
          title="Includes hidden topics and post IDs"
        >
          <Copy /> {copied ? "JSON copied" : "Copy JSON"}
        </button>
      </div>
      <p>
        MDT suggests topics on this device. Only interests you choose and
        publish appear on your profile.
      </p>
      {error && <p role="alert">{error}</p>}
      {busy && <p role="status">Updating interests…</p>}
      {data && (
        <fieldset disabled={busy}>
          <div className="interest-privacy">
            <div>
              <label>
                <input
                  type="checkbox"
                  checked={data.tracking}
                  onChange={(e) =>
                    load({ type: "track_reads", enabled: e.target.checked })
                  }
                />
                Use reading history
              </label>
              <p>
                Save up to 128 public posts viewed for 5 seconds or more.
                Turning this off clears your history.
              </p>
            </div>
            {data.tracking && (
              <div className="interest-tools">
                {confirm ? (
                  <>
                    <button onClick={() => load({ type: "clear_reads" })}>
                      Confirm clear
                    </button>
                    <button onClick={() => setConfirm(false)}>Cancel</button>
                  </>
                ) : (
                  <>
                    <span>{data.read_count} saved</span>
                    <button
                      disabled={!data.read_count}
                      onClick={() => setConfirm(true)}
                    >
                      Clear reads
                    </button>
                  </>
                )}
              </div>
            )}
          </div>
          <div className="interest-tools interest-choice">
            <div role="group" aria-label="Interest sources">
              {(Object.keys(sections) as (keyof typeof sections)[]).map((k) => (
                <button
                  key={k}
                  aria-pressed={k === section}
                  onClick={() => {
                    select(k);
                    expand("");
                  }}
                >
                  {sections[k]}
                </button>
              ))}
            </div>
            {!!labels.length && (
              <button
                className="profile-link"
                disabled={labels.length > remaining}
                onClick={() => review(labels)}
              >
                Review {labels.length} on profile <ArrowRight />
              </button>
            )}
          </div>
          <p>
            {section === "expressed"
              ? "From your public writing, questions and answers."
              : section === "engaged"
                ? "From posts you like, bookmark, reply to or repost" +
                  (data.tracking ? " and posts you read." : ".")
                : "These topics are excluded from the listed source. Your public profile stays the same."}
          </p>
          {section !== "hidden" && !!rows.length && (
            <div className="interest-legend">
              <span>Choose for profile</span>
              <span>Last 30 days</span>
              <span>Prior 30</span>
            </div>
          )}
          {!rows.length && (
            <p className="interest-empty">
              {section === "hidden"
                ? "No topics hidden."
                : "No suggestions yet. Refresh after more activity."}
            </p>
          )}
          {rows.map(({ id, group, topic }) => {
            const active = expanded === id;
            const checked = chosen.some((row) => row.id === id);
            const eligibility = unavailable(topic.label);
            return (
              <div key={id} className="interest-row">
                {topic.hidden ? (
                  <div className="interest-tools">
                    <strong>{topic.label}</strong>{" "}
                    <span>{sections[group]}</span>
                    <button
                      onClick={() =>
                        load({
                          type: "edit",
                          group,
                          key: topic.key,
                          label:
                            topic.original === topic.label ? null : topic.label,
                          hidden: false,
                        })
                      }
                    >
                      <Undo2 /> Restore
                    </button>
                  </div>
                ) : (
                  <>
                    <div className="interest-summary">
                      <input
                        type="checkbox"
                        aria-label={"Choose " + topic.label + " for profile"}
                        checked={checked}
                        disabled={
                          !!eligibility ||
                          (!checked && labels.length >= remaining)
                        }
                        title={eligibility || "Choose for public profile draft"}
                        onChange={() =>
                          choose(
                            checked
                              ? selected.filter((k) => k !== id)
                              : [...selected, id],
                          )
                        }
                      />
                      <button
                        aria-label={"Why " + topic.label + "?"}
                        aria-expanded={active}
                        onClick={() => expand(active ? "" : id)}
                      >
                        <strong>{topic.label}</strong>
                        <span className="interest-activity" aria-hidden="true">
                          <span
                            style={{
                              width: (topic.recent / maxActivity) * 100 + "%",
                            }}
                          />
                          <span
                            style={{
                              width: (topic.previous / maxActivity) * 100 + "%",
                            }}
                          />
                        </span>
                        <span>
                          {topic.recent} <small> / {topic.previous}</small>
                        </span>
                        <ChevronRight />
                      </button>
                    </div>
                    {active && (
                      <InterestDetails
                        topic={topic}
                        group={group}
                        change={load}
                        open={open}
                        eligibility={eligibility}
                        review={review}
                      />
                    )}
                  </>
                )}
              </div>
            );
          })}
          <p className="interest-note">
            Copy JSON includes all topics, including hidden ones, and references
            to the posts behind them.
          </p>
        </fieldset>
      )}
    </section>
  );
}

export function SuggestedReading({
  author,
  name,
  bookmarks,
  open,
}: {
  author: string;
  name: string;
  bookmarks: string[];
  open: Open;
}) {
  const [data, setData] = useState<InterestComparison>();
  const [error, fail] = useState(false);
  const [attempt, retry] = useState(0);
  useEffect(() => {
    let active = true;
    setData(undefined);
    fail(false);
    interestComparison(author, bookmarks)
      .then((result) => {
        if (active) setData(result);
      })
      .catch(() => {
        if (active) fail(true);
      });
    return () => {
      active = false;
    };
  }, [author, JSON.stringify(bookmarks), attempt]);
  if (error)
    return (
      <p className="profile-hint">
        Local recommendations unavailable.
        <button className="profile-link" onClick={() => retry(attempt + 1)}>
          Retry
        </button>
      </p>
    );
  if (!data)
    return (
      <p role="status" className="profile-hint">
        Checking for related interests…
      </p>
    );
  if (!data.related.length && !data.recommendations.length) return null;
  return (
    <div className="interest-matches">
      {!!data.related.length && (
        <section>
          <h3>Related interests</h3>
          <p>
            Possible connections between the interests on your public profiles.
          </p>
          <table>
            <thead>
              <tr>
                <th>You</th>
                <th>{name}</th>
              </tr>
            </thead>
            <tbody>
              {data.related.map(({ mine, theirs }) => (
                <tr key={JSON.stringify([mine, theirs])}>
                  <td>{mine}</td>
                  <td>{theirs}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </section>
      )}
      {!!data.recommendations.length && (
        <section>
          <h3>
            <LockKeyhole /> Posts for you
          </h3>
          <p>
            Picked on this device using your public and private interests. Only
            you see these matches.
          </p>
          {data.recommendations.map(({ post, interests }) => (
            <button
              key={post.id}
              className="profile-post"
              onClick={() => open(post)}
            >
              <span className="profile-post-title">
                {interests.join(" · ")}
                <ArrowUpRight />
              </span>
              <span>{plain(post)}</span>
            </button>
          ))}
        </section>
      )}
    </div>
  );
}
