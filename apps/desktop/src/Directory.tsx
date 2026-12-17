import { useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Bell, Hash, Search } from "lucide-react";
import { Seal, Sheet } from "./FeedTools";
import { Button } from "./components/ui";
import type { Snapshot, Post } from "./types";
import { strip } from "./display";

export type Section = "Tags" | "People";
type Index = { people: [string, string][]; tags: [string, number][] };
const storageKey = (me: string) => "mdt:tag-alerts:" + me;
const tagOf = (token: string) => token.split(":")[1];
const short = (key: string) => key.slice(0, 8) + "…" + key.slice(-4);
export function useDirectory(
  data: Snapshot | undefined,
  report: (s: string) => void,
) {
  const [index, setIndex] = useState<Index>();
  const [tokens, setTokens] = useState<string[]>([]);
  const [section, show] = useState<Section>();
  const me = data?.author;
  useEffect(() => {
    if (!me) return;
    try {
      const stored = JSON.parse(localStorage.getItem(storageKey(me)) ?? "[]");
      if (Array.isArray(stored))
        setTokens(
          stored.filter(
            (t) => typeof t === "string" && t.startsWith("mdt-tag-v1:"),
          ),
        );
    } catch {
      report("Could not load tag alerts.");
    }
  }, [me, report]);
  function update(next: string[]) {
    if (!me) return;
    try {
      localStorage.setItem(storageKey(me), JSON.stringify(next));
      setTokens(next);
    } catch {
      report("Could not save tag alerts.");
    }
  }
  // A sync can add older or filtered posts without changing the first ID.
  // Native snapshots replace the first post (or the empty feed), while
  // appending older pages and local UI updates preserve its identity.
  const firstPage = data?.feed.posts[0] ?? data?.feed;
  useEffect(() => {
    if (!me) return;
    let current = true;
    invoke<Index>("directory")
      .then((result) => {
        if (current && result.people) setIndex(result);
      })
      .catch((e) => {
        if (current) report(String(e));
      });
    return () => {
      current = false;
    };
  }, [me, firstPage, report]);
  const people = useMemo(() => {
    const all = new Map(index?.people);
    for (const c of data?.contacts ?? [])
      if (!all.has(c.author)) all.set(c.author, c.name);
    for (const p of data?.feed.posts ?? [])
      if (p.metadata.author !== me && !all.has(p.metadata.author))
        all.set(p.metadata.author, p.metadata.name);
    return Array.from(all);
  }, [index, data, me]);
  const tags = useMemo(() => {
    const all = new Map(index?.tags);
    for (const t of tokens) if (!all.has(tagOf(t))) all.set(tagOf(t), 0);
    return Array.from(all);
  }, [index, tokens]);
  return { people, tags, section, show, tokens, update, me };
}
type DirectoryState = ReturnType<typeof useDirectory>;
export function Directory({
  state,
  person,
  tag,
  choose,
  connect,
}: {
  state: DirectoryState;
  person: string;
  tag: string;
  choose: (section: Section, key: string) => void;
  connect?: (author: string, name: string) => void;
}) {
  const { section, show, tags, people, tokens, update, me } = state;
  const [query, search] = useState("");
  const [slug, setSlug] = useState("");
  const [recipient, setRecipient] = useState("");
  const [token, setToken] = useState("");
  const [feedback, say] = useState("");
  const [created, setCreated] = useState("");
  const [handle, setHandle] = useState("");
  useEffect(() => {
    search("");
    say("");
    setToken("");
    setCreated("");
    setRecipient("");
    setSlug("");
    if (section === "Tags")
      void invoke<{ settings: { accounts: { bluesky?: { handle: string } } } }>(
        "social_snapshot",
      )
        .then((s) => setHandle(s.settings.accounts.bluesky?.handle ?? ""))
        .catch((e) => say(String(e)));
  }, [section]);
  const active = new Set(tokens.map(tagOf));
  function select(kind: Section, key: string) {
    show(undefined);
    choose(kind, key);
  }
  function entries(kind: Section, full = false) {
    const rows = kind === "Tags" ? tags : people;
    const q = query.trim().toLowerCase().replace(/^#/, "");
    const matches = full
      ? rows.filter(([id, name]) =>
          [id, String(name)].some((v) => v.toLowerCase().includes(q)),
        )
      : rows.slice(0, 8);
    return matches.map(([id, name]) => {
      const isTag = kind === "Tags";
      const [owner, label] = id.split("/o/");
      return (
        <div key={id} className="directory-line">
          <Button
            className={
              "nav-item " + ((isTag ? tag : person) === id ? "active" : "")
            }
            data-tip={id}
            onClick={() => select(kind, id)}
          >
            {isTag ? <Hash size={15} /> : <Seal id={id} />}
            <span>{isTag ? label : name}</span>
            {isTag && active.has(id) && (
              <Bell size={12} aria-label="Alerts enabled" />
            )}
            {isTag ? (
              <small>{owner}</small>
            ) : full ? (
              <small>{short(id)}</small>
            ) : null}
          </Button>
          {full && !isTag && connect && id !== me && (
            <Button
              variant="ghost"
              onClick={() => {
                show(undefined);
                connect(id, String(name));
              }}
            >
              Connect
            </Button>
          )}
          {full &&
            isTag &&
            (active.has(id) ? (
              <button
                onClick={() => update(tokens.filter((t) => tagOf(t) !== id))}
              >
                Mute
              </button>
            ) : (
              <small>{name}</small>
            ))}
        </div>
      );
    });
  }
  async function accept(value: string) {
    const tag = await invoke<string>("verify_tag_invite", { token: value });
    update([...tokens.filter((t) => tagOf(t) !== tag), value]);
    setToken("");
    say("Activity alerts on for #" + tag);
  }
  return (
    <>
      <div className="people directory-rail">
        {(["Tags", "People"] as const).map((kind) => (
          <div key={kind}>
            <button
              className="sidebar-tag"
              aria-label={"Browse all " + kind.toLowerCase()}
              onClick={() => show(kind)}
            >
              {kind}
              <Search size={13} />
            </button>
            {entries(kind)}
            {(kind === "Tags" ? tags : people).length > 8 && (
              <button className="browse-all" onClick={() => show(kind)}>
                Show all {(kind === "Tags" ? tags : people).length}
              </button>
            )}
            {kind === "Tags" && !tags.length && (
              <button className="browse-all" onClick={() => show(kind)}>
                Create or join a tag
              </button>
            )}
          </div>
        ))}
      </div>
      {section && (
        <Sheet title={section} close={() => show(undefined)}>
          <div className="directory-panel">
            <input
              key={section}
              className="directory-query"
              type="search"
              aria-label={"Search all " + section.toLowerCase()}
              placeholder={
                section === "Tags"
                  ? "Find a tag or namespace…"
                  : "Find a name or signing key…"
              }
              value={query}
              onChange={(e) => search(e.target.value)}
              onKeyDown={(e) => {
                if (e.key !== "Enter" || e.nativeEvent.isComposing) return;
                e.preventDefault();
                e.stopPropagation();
                e.currentTarget.parentElement
                  ?.querySelector<HTMLButtonElement>(
                    ".directory-results button",
                  )
                  ?.click();
              }}
            />
            <div className="directory-results">{entries(section, true)}</div>
            {section === "Tags" && (
              <>
                <p>
                  Posts are public. Only accepted invitations add tag alerts to
                  Activity.
                </p>
                <details>
                  <summary>Create a tag or invite someone</summary>
                  {handle ? (
                    <form
                      onSubmit={async (e) => {
                        e.preventDefault();
                        say("");
                        setCreated("");
                        try {
                          const value = await invoke<string>("tag_invite", {
                            slug,
                            recipient: recipient || me,
                          });
                          if (!recipient) await accept(value);
                          else {
                            setCreated(value);
                            say(
                              "Share this invitation privately with the selected person.",
                            );
                          }
                        } catch (e) {
                          say(String(e));
                        }
                      }}
                    >
                      <label>
                        #{handle}/o/
                        <input
                          required
                          aria-label="Tag slug"
                          pattern="[a-z0-9]+(-[a-z0-9]+)*"
                          maxLength={63}
                          placeholder="design"
                          value={slug}
                          onChange={(e) => {
                            setSlug(e.target.value);
                            setCreated("");
                          }}
                        />
                      </label>
                      <select
                        aria-label="Invite recipient"
                        value={recipient}
                        onChange={(e) => {
                          setRecipient(e.target.value);
                          setCreated("");
                        }}
                      >
                        <option value="">Myself</option>
                        {people.map(([id, name]) => (
                          <option key={id} value={id}>
                            {name} · {short(id)}
                          </option>
                        ))}
                      </select>
                      <Button type="submit" variant="primary">
                        {recipient ? "Create invite" : "Add tag"}
                      </Button>
                      {created && (
                        <>
                          <input
                            aria-label="Signed invitation"
                            value={created}
                            readOnly
                            onFocus={(e) => e.target.select()}
                          />
                          <Button
                            type="button"
                            onClick={() =>
                              navigator.clipboard.writeText(created).then(
                                () => say("Invite copied"),
                                () =>
                                  say(
                                    "Select the invitation to copy it manually.",
                                  ),
                              )
                            }
                          >
                            Copy invite
                          </Button>
                        </>
                      )}
                    </form>
                  ) : (
                    <p>
                      Connect Bluesky in Profile to create tags under your
                      handle.
                    </p>
                  )}
                </details>
                <details>
                  <summary>Accept an invitation</summary>
                  <form
                    onSubmit={(e) => {
                      e.preventDefault();
                      accept(token.trim()).catch((e) => say(String(e)));
                    }}
                  >
                    <input
                      required
                      aria-label="Paste invitation"
                      placeholder="Paste your signed invitation"
                      value={token}
                      onChange={(e) => setToken(e.target.value)}
                    />
                    {token && (
                      <p>
                        Check the sender’s signing key with them before
                        accepting. The signature alone cannot verify a handle.{" "}
                        <code>{token.split(":")[2]}</code>
                      </p>
                    )}
                    <Button type="submit">Accept invite</Button>
                  </form>
                </details>
                {feedback && <p role="status">{feedback}</p>}
              </>
            )}
          </div>
        </Sheet>
      )}
    </>
  );
}
export function TagActivity({
  tokens,
  open,
}: {
  tokens: string[];
  open: (p: Post) => void;
}) {
  const [events, setEvents] = useState<Post[]>([]);
  const [error, setError] = useState("");
  useEffect(() => {
    if (tokens.length)
      void invoke<Post[]>("tag_activity", { invites: tokens })
        .then(setEvents)
        .catch((e) => setError(String(e)));
  }, [tokens]);
  if (!tokens.length) return null;
  return (
    <div className="activity-list">
      <p>{error || "Tag alerts"}</p>
      {events.map((post) => (
        <button key={post.id} onClick={() => open(post)}>
          <strong>{post.metadata.name}</strong>
          <span>{strip(post.body).slice(0, 220)}</span>
        </button>
      ))}
      {!events.length && !error && <small>No tagged posts yet.</small>}
    </div>
  );
}
