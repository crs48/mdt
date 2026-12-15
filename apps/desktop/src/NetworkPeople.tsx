import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  BadgeCheck,
  Check,
  ChevronRight,
  CircleCheck,
  CircleDashed,
  ClipboardCopy,
  Clock3,
  FileText,
  Search,
  UserCheck,
  UserPlus,
  X,
} from "lucide-react";
import { Seal, timeLabel } from "./FeedTools";
import { Button } from "./components/ui";
import { ConnectionMap } from "./ConnectionMap";
import { plain, relation } from "./relations";
import { suggestedPeople, type Suggestion } from "./suggestedPeople";
import type { Post, Snapshot } from "./types";
import type { DiscoveryState, Match } from "./Discovery";

export type Person = {
  id: string;
  name: string;
  match?: Match;
  following: boolean;
  state:
    "synced" | "waiting" | "matched" | "following" | "expired" | "suggested";
  suggestion?: { reason: string; excerpt: string };
};

function peopleFor(
  discovery: DiscoveryState,
  contacts: Snapshot["contacts"],
  known: [string, string][],
) {
  const list = new Map<string, Person>();
  const names = new Map(known);
  const followed = new Map(contacts.map((c) => [c.author, c.name]));
  const { state } = discovery;
  for (const match of state?.matches ?? []) {
    const { author: id, handle } = match.binding;
    const following = followed.has(id);
    const name = names.get(id) || followed.get(id) || "@" + handle;
    const waiting =
      following && state?.config.enabled && state.config.sync_connections;
    list.set(id, {
      id,
      name,
      match,
      following,
      state: !valid(match)
        ? "expired"
        : match.last_sync
          ? "synced"
          : waiting
            ? "waiting"
            : "matched",
    });
  }
  for (const { author: id, name } of contacts) {
    if (!list.has(id))
      list.set(id, {
        id,
        name: names.get(id) || name || id.slice(0, 10) + "…",
        following: true,
        state: "following",
      });
  }
  return [...list.values()];
}
function valid(match: Match) {
  return match.binding.expires_at > Date.now() / 1000;
}
function platform(match: Match) {
  return (
    (
      { bluesky: "Bluesky", x: "X", substack: "Substack" } as Record<
        string,
        string
      >
    )[match.binding.platform] ?? match.binding.platform
  );
}
const short = (id: string) => id.slice(0, 8) + "…" + id.slice(-6);
function byline(p: Person) {
  if (!p.match) return "MDT · " + short(p.id);
  const handle = "@" + p.match.binding.handle;
  return platform(p.match) + (p.name === handle ? "" : " · " + handle);
}

function PersonStatus({ person: p }: { person: Person }) {
  if (p.state === "expired")
    return (
      <span className="net-sync" data-state="waiting">
        <Clock3 />
        Refresh needed
      </span>
    );
  if (p.match?.last_sync)
    return (
      <span
        className="net-sync"
        data-state="synced"
        title={new Date(p.match.last_sync * 1000).toLocaleString()}
      >
        <CircleCheck />
        Synced <time>{timeLabel(p.match.last_sync)}</time>
      </span>
    );
  if (p.state === "waiting")
    return (
      <span className="net-sync" data-state="waiting">
        <Clock3 />
        Waiting for peer
      </span>
    );
  if (p.following)
    return (
      <span className="net-sync">
        <UserCheck />
        Following
      </span>
    );
  return (
    <span className="net-sync">
      <BadgeCheck />
      Matched
    </span>
  );
}

function LocalSuggestions({
  people,
  select,
}: {
  people: Person[];
  select: (person: Person) => void;
}) {
  const [items, setItems] = useState<Suggestion[]>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  async function find() {
    setBusy(true);
    setItems(undefined);
    setError("");
    try {
      const feed = await invoke<Snapshot>("snapshot", { following: true });
      const rows = await suggestedPeople(
        feed,
        (ids) => invoke<Post[]>("suggestion_posts", { ids }),
        relation,
      );
      setItems(rows);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  // A match or a new follow can arrive while exploring the suggestions.
  const connected = new Set(people.map((p) => p.id));
  const following = new Set(people.filter((p) => p.following).map((p) => p.id));
  const rows = items
    ?.filter(
      (r) =>
        !connected.has(r.post.metadata.author) &&
        [...r.sources].every((source) => following.has(source)),
    )
    .slice(0, 5);
  return (
    <section className="net-suggestions" aria-label="Through people you follow">
      <div className="net-line">
        <h3>Through people you follow</h3>
        <Button variant="ghost" disabled={busy} onClick={find}>
          {busy
            ? "Looking…"
            : items
              ? "Refresh suggestions"
              : "Show suggestions"}
        </Button>
      </div>
      <p>
        Uses recent public replies, quotes and reposts on this device. Works
        while discovery is paused.
      </p>
      {error && (
        <p className="net-error" role="alert">
          {error}
        </p>
      )}
      {rows && !rows.length && (
        <p role="status">
          No new authors found. Check again after syncing more posts.
        </p>
      )}
      {rows?.map(({ post, via, action, sources }) => {
        const { author: id, name } = post.metadata;
        const reason = `${via} ${action} this post`;
        const text = plain(post);
        const excerpt = text.length > 140 ? text.slice(0, 140) + "…" : text;
        return (
          <button
            key={id}
            className="network-person"
            onClick={() =>
              select({
                id,
                name,
                following: false,
                state: "suggested",
                suggestion: { reason, excerpt },
              })
            }
          >
            <Seal id={id} />
            <span className="net-byline">
              <strong>
                <bdi>{name}</bdi>
              </strong>
              <small>
                <bdi>{reason}</bdi>
                {sources.size > 1 && ` · Seen through ${sources.size - 1} more`}
              </small>
            </span>
            <ChevronRight className="net-chevron" />
          </button>
        );
      })}
    </section>
  );
}

export function NetworkPeople({
  discovery,
  contacts,
  known,
  select,
  invite,
  discover,
}: {
  discovery: DiscoveryState;
  contacts: Snapshot["contacts"];
  known: [string, string][];
  select: (person: Person) => void;
  invite?: () => void;
  discover: () => void;
}) {
  const [query, search] = useState("");
  const [filter, setFilter] = useState("All");
  const [limit, show] = useState(12);
  const people = peopleFor(discovery, contacts, known);
  const groups = [
    { label: "All", list: people },
    { label: "Following", list: people.filter((p) => p.following) },
    { label: "New", list: people.filter((p) => p.match?.new) },
    { label: "Waiting", list: people.filter((p) => p.state === "waiting") },
  ];
  const term = query.trim().toLowerCase().replace(/^@/, "");
  const rows = groups
    .find((g) => g.label === filter)!
    .list.filter(
      (p) =>
        !term ||
        [p.name, p.id, p.match?.binding.handle].some((v) =>
          v?.toLowerCase().includes(term),
        ),
    );
  const filtered = !!query || filter !== "All";
  const clear = () => {
    search("");
    setFilter("All");
    show(12);
  };
  const unseen = groups[2].list.length;
  function choose(id: string) {
    const selected = rows.find((p) => p.id === id);
    if (selected) select(selected);
  }
  return (
    <>
      <ConnectionMap
        key={filter + term}
        people={rows}
        select={choose}
        invite={invite}
        discover={discover}
        filtered={filtered}
        clear={clear}
      />
      <section className="net-directory" aria-label="People">
        <div className="net-line">
          <h3>
            People <span>{people.length}</span>
          </h3>
          <div className="net-search">
            <Search aria-hidden="true" />
            <input
              aria-label="Search people"
              placeholder="Search people"
              value={query}
              onChange={(e) => {
                search(e.target.value);
                show(12);
              }}
              onKeyDown={(e) => {
                if (e.key === "Escape") search("");
              }}
            />
            {query && (
              <button aria-label="Clear search" onClick={() => search("")}>
                <X />
              </button>
            )}
          </div>
        </div>
        <div className="net-filter-line">
          <div className="net-filters" role="group" aria-label="Filter people">
            {groups.map(({ label, list }) => (
              <button
                key={label}
                aria-pressed={filter === label}
                aria-label={label}
                onClick={() => {
                  setFilter(label);
                  show(12);
                }}
              >
                {label}
                {label !== "All" && !!list.length && (
                  <span data-new={label === "New"}>{list.length}</span>
                )}
              </button>
            ))}
          </div>
          {!!unseen && (
            <button
              className="net-read"
              aria-label="Mark all as read"
              disabled={discovery.busy}
              onClick={async () => {
                if ((await discovery.run("seen")) && filter === "New")
                  setFilter("All");
              }}
            >
              <Check />
              <span>Mark all as read</span>
            </button>
          )}
        </div>
        {rows.slice(0, limit).map((p) => (
          <button
            key={p.id}
            className="network-person"
            onClick={() => select(p)}
          >
            <Seal id={p.id} />
            <span className="net-byline">
              <strong>
                <bdi>{p.name}</bdi>
                {p.match && valid(p.match) && (
                  <BadgeCheck aria-label="Verified account" size={14} />
                )}
                {p.match?.new && <i aria-label="New match" />}
              </strong>
              <small>{byline(p)}</small>
            </span>
            <PersonStatus person={p} />
            <ChevronRight className="net-chevron" />
          </button>
        ))}
        {rows.length > limit && (
          <Button
            className="net-more"
            variant="ghost"
            onClick={() => show(limit + 24)}
          >
            Show more · {rows.length - limit} remaining
          </Button>
        )}
        {!rows.length && (
          <div className="net-empty">
            <CircleDashed />
            <strong>
              {term
                ? "No people found"
                : filter === "Waiting"
                  ? "Nobody is waiting for a peer"
                  : filter === "New"
                    ? "No new matches"
                    : filter === "Following"
                      ? "You’re not following anyone yet"
                      : "Your connections will appear here"}
            </strong>
            {filtered ? (
              <button onClick={clear}>Clear filters</button>
            ) : (
              <p>
                Find friends from your connected accounts or follow an author
                from a post.
              </p>
            )}
          </div>
        )}
        {!filtered && contacts.length > 0 && (
          <LocalSuggestions people={people} select={select} />
        )}
      </section>
    </>
  );
}

export function PersonDetails({
  person: p,
  refresh,
  posts,
  connect,
  discover,
}: {
  person: Person;
  refresh: () => Promise<void>;
  posts: () => void;
  connect: () => void;
  discover: () => void;
}) {
  const [following, setFollowing] = useState(p.following);
  const [busy, setBusy] = useState(false);
  const [copied, setCopied] = useState(false);
  const [error, setError] = useState("");
  const [confirm, ask] = useState(false);
  const match = p.match;
  async function follow() {
    if (following && !confirm) {
      ask(true);
      return;
    }
    setBusy(true);
    setError("");
    try {
      await invoke("follow", {
        author: p.id,
        name: match?.binding.handle || p.name,
        enabled: !following,
      });
      setFollowing(!following);
      ask(false);
      await refresh();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }
  return (
    <div className="net-form net-person-info">
      <div className="net-info-heading">
        <Seal id={p.id} />
        <div>
          <h3 dir="auto">{p.name}</h3>
          <p>{match ? byline(p) : "MDT"}</p>
        </div>
      </div>
      {p.suggestion && (
        <div>
          <strong dir="auto">{p.suggestion.reason}</strong>
          <p dir="auto">{p.suggestion.excerpt}</p>
        </div>
      )}
      {match && (
        <dl>
          <div>
            <dt>Account</dt>
            <dd>
              {valid(match)
                ? "Verified on " + platform(match)
                : "Verification expired"}
            </dd>
          </div>
          <div>
            <dt>First matched</dt>
            <dd>{new Date(match.first_seen * 1000).toLocaleDateString()}</dd>
          </div>
          <div>
            <dt>Last sync</dt>
            <dd>
              {match.last_sync
                ? new Date(match.last_sync * 1000).toLocaleString()
                : "No sync recorded"}
            </dd>
          </div>
        </dl>
      )}
      <div className="net-key">
        <div className="net-line">
          <strong>Public MDT key</strong>
          <Button
            variant="ghost"
            onClick={async () => {
              try {
                await navigator.clipboard.writeText(p.id);
                setCopied(true);
                setError("");
              } catch {
                setError("Select the public key below to copy it manually.");
              }
            }}
          >
            {copied ? <Check /> : <ClipboardCopy />}
            {copied ? "Copied" : "Copy key"}
          </Button>
        </div>
        <code>
          {p.id.slice(0, 32)}
          <wbr />
          {p.id.slice(32)}
        </code>
      </div>
      {match && !valid(match) ? (
        <p>
          Check discovery again to refresh this account’s verification.{" "}
          <button onClick={discover}>Find people</button>
        </p>
      ) : (
        p.state === "waiting" &&
        following && (
          <p>
            MDT hasn’t synced with this person yet. If they’ve shared a ticket,
            you can <button onClick={connect}>connect directly</button>.
          </p>
        )
      )}
      {error && <p role="alert">{error}</p>}
      <footer>
        <Button disabled={busy} variant="secondary" onClick={follow}>
          {following ? <UserCheck /> : <UserPlus />}
          {following ? (confirm ? "Confirm unfollow" : "Unfollow") : "Follow"}
        </Button>
        <Button variant="primary" onClick={posts}>
          <FileText />
          View posts
        </Button>
      </footer>
    </div>
  );
}
