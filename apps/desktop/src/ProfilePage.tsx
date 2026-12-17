import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState, type ReactNode } from "react";
import {
  ArrowRight,
  ArrowUpRight,
  Check,
  ChevronRight,
  Copy,
  FileText,
  Link2,
  LockKeyhole,
  MessageCircleQuestion,
  MessagesSquare,
  Pencil,
  Search,
  Settings2,
  Star,
  UserCheck,
  UserPlus,
  UsersRound,
  X,
} from "lucide-react";
import { Button } from "./components/ui";
import { Seal, Sheet, timeLabel } from "./FeedTools";
import { plain } from "./relations";
import { webUrl } from "./display";
import {
  Compare,
  PageEnd,
  Response,
  answer,
  type Destination,
} from "./Questions";
import {
  filters,
  useQuestionPage,
  type Filter,
  type Pages,
  type Question,
} from "./questionPages";
import { ProfileCover } from "./ProfileCover";
import { ProfileEditor } from "./ProfileEditor";
import { InterestStudio, SuggestedReading } from "./InterestStudio";
import { topicKey as keyOf } from "./interests";
import {
  followAuthor,
  readProfile,
  rootOf,
  type PublicProfile,
} from "./publicProfile";
import type { Post, Snapshot } from "./types";
import "./profile.css";

const tabs = ["Overview", "Posts", "Questions", "Answers"] as const;
type Tab = (typeof tabs)[number] | "Compare" | "Interests" | "Account";
export type ProfileLocation = { author: string; name?: string; tab?: Tab };
type Contacts = Snapshot["contacts"];
const lists = {
  following: "Following",
  followers: "Followers",
  mutuals: "Mutuals",
};
type List = keyof typeof lists;
type Connections = {
  following: Contacts | null;
  followers: Contacts;
  mutuals: Contacts | null;
  follows_you: boolean | null;
};
type Props = {
  location: ProfileLocation;
  snapshot: Snapshot;
  bookmarks: string[];
  known: [string, string][];
  visit: (id: string, name?: string) => void;
  question: (d: Destination) => void;
  post: (p: Post) => void;
  feed: (author: string) => void;
  refresh: () => Promise<void>;
  published: () => void;
  questionVersion: number;
  notice: (s: string) => void;
  report: (s: string) => void;
  connect?: (author: string, name: string) => void;
  website: ReactNode;
  children: ReactNode;
};
const short = (key: string) => key.slice(0, 8) + "…" + key.slice(-4);

function People({
  section,
  connections,
  own,
  close,
  visit,
}: {
  section: List;
  connections: Connections;
  own: boolean;
  close: () => void;
  visit: Props["visit"];
}) {
  const [query, setQuery] = useState("");
  const [limit, setLimit] = useState(60);
  const people = connections[section];
  const matches = people?.filter((p) =>
    (p.name + " " + p.author)
      .toLowerCase()
      .includes(query.trim().toLowerCase()),
  );
  return (
    <Sheet title={lists[section]} close={close}>
      <div className="profile-people">
        <p>
          {!people
            ? "This person hasn’t shared a following list."
            : section === "followers"
              ? "People whose public profiles on this device list this account. Private follows aren’t counted."
              : section === "following"
                ? own
                  ? "Your current follows on this device. Sharing a list requires publishing it from Edit profile."
                  : "From their last shared list on this device."
                : own
                  ? "People you follow who publicly follow you back."
                  : "People you follow who also appear in their shared following list."}
        </p>
        {!!people?.length && (
          <label>
            <Search size={15} />
            <input
              type="search"
              aria-label="Search connections"
              placeholder="Search by name or key"
              value={query}
              onChange={(e) => {
                setLimit(60);
                setQuery(e.target.value);
              }}
            />
          </label>
        )}
        {matches?.slice(0, limit).map((p) => (
          <button
            className="profile-contact"
            key={p.author}
            onClick={() => {
              close();
              visit(p.author, p.name);
            }}
          >
            <Seal id={p.author} />
            <span>
              {p.name || short(p.author)}
              {p.name && <small>{short(p.author)}</small>}
            </span>
            <ChevronRight />
          </button>
        ))}
        {matches && matches.length > limit && (
          <Button onClick={() => setLimit(limit + 60)}>Show more</Button>
        )}
        {matches?.length === 0 && (
          <p>{query ? "No matches." : "No connections to show here yet."}</p>
        )}
      </div>
    </Sheet>
  );
}

function PostLink({
  post,
  caption,
  open,
}: {
  post: Post | null;
  caption?: string;
  open: Props["post"];
}) {
  return (
    <button
      className="profile-post"
      disabled={!post}
      onClick={() => post && open(post)}
    >
      <span className="profile-post-title">
        {caption ? (
          <strong>{caption}</strong>
        ) : (
          <>
            <FileText />
            {post ? timeLabel(post.metadata.created_at) : "Featured post"}
          </>
        )}
        <ArrowUpRight />
      </span>
      <span>{post ? plain(post) : "Post unavailable on this device."}</span>
    </button>
  );
}

function PromptLink({
  q,
  author,
  open,
}: {
  q: Question;
  author?: string;
  open: Props["question"];
}) {
  const a = author && answer(q, author);
  return (
    <button className="profile-prompt" onClick={() => open({ id: q.post.id })}>
      <div>
        <small>{q.prompt.prompt}</small>
        {a ? (
          <Response q={q} a={a} />
        ) : (
          <span>
            {q.total} {q.total === 1 ? "answer" : "answers"}
          </span>
        )}
      </div>
      <ChevronRight />
    </button>
  );
}

function QuestionList({
  pages,
  author,
  open,
}: {
  pages: Pages;
  author?: string;
  open: Props["question"];
}) {
  const noun = author ? "answers" : "questions";
  return (
    <>
      {pages.data && (
        <p className="profile-hint">
          {pages.data.total
            ? `${pages.data.total} public ${pages.data.total === 1 ? noun.slice(0, -1) : noun} on this device`
            : `No public ${noun} on this device yet.`}
        </p>
      )}
      {pages.data?.items.map((q) => (
        <PromptLink key={q.post.id} q={q} author={author} open={open} />
      ))}
      <PageEnd pages={pages} noun={noun} />
    </>
  );
}

function Follow({
  author,
  name,
  following,
  refresh,
  report,
}: {
  author: string;
  name: string;
  following: boolean;
  refresh: Props["refresh"];
  report: Props["report"];
}) {
  const [confirm, setConfirm] = useState(false);
  const [busy, setBusy] = useState(false);
  async function toggle() {
    if (following && !confirm) return setConfirm(true);
    setBusy(true);
    try {
      await followAuthor(author, name, !following);
      setConfirm(false);
      await refresh();
    } catch (e) {
      report(String(e));
    } finally {
      setBusy(false);
    }
  }
  return (
    <>
      {confirm && (
        <Button aria-label="Cancel unfollow" onClick={() => setConfirm(false)}>
          <X />
        </Button>
      )}
      <Button
        disabled={busy}
        variant={following ? "secondary" : "primary"}
        onClick={toggle}
      >
        {following ? <UserCheck /> : <UserPlus />}
        {following ? (confirm ? "Confirm unfollow" : "Following") : "Follow"}
      </Button>
    </>
  );
}

export function ProfilePage({
  location,
  snapshot,
  bookmarks,
  known,
  visit,
  question,
  post,
  feed,
  refresh,
  published,
  questionVersion,
  notice,
  report,
  connect,
  website,
  children,
}: Props) {
  const { author } = location;
  const me = snapshot.author,
    own = author === me;
  const [tab, setTab] = useState<Tab>(location.tab ?? "Overview");
  const navigation = useRef<HTMLElement>(null);
  function choose(next: Tab) {
    setTab(next);
    const nav = navigation.current;
    if (nav && nav.getBoundingClientRect().top < 52)
      nav.scrollIntoView({ block: "start" });
  }
  const [profile, setProfile] = useState<PublicProfile>();
  const [mine, setMine] = useState<PublicProfile>();
  const [graph, setGraph] = useState<Connections>();
  const [dialog, show] = useState<List | "edit">();
  const [suggestions, setSuggestions] = useState<string[]>([]);
  const sections: Tab[] = own
    ? ["Overview", "Posts", "Interests", "Questions", "Answers", "Account"]
    : [...tabs, "Compare"];
  function closeEditor() {
    setSuggestions([]);
    show(undefined);
  }
  const [filter, select] = useState<Filter>("All");
  const [version, retry] = useState(0);
  const [error, fail] = useState("");
  const [graphError, failGraph] = useState("");
  const [moreError, failMore] = useState("");
  const canEdit = !!profile && (!profile.following || !!graph || !!graphError);
  const [loading, load] = useState(false);
  const [copied, copiedKey] = useState(false);
  const [showKey, reveal] = useState(false);
  const [featuredOnly, feature] = useState(false);
  const revision = version + questionVersion;
  const comparison = useQuestionPage(
    !own && (tab === "Compare" || tab === "Overview")
      ? {
          scope: "compare",
          person: author,
          filter: tab === "Compare" ? filters[filter] : "all",
        }
      : null,
    revision,
    me,
  );
  const featured = useQuestionPage(
    { scope: "featured", person: author },
    revision,
    me,
  );
  const history = useQuestionPage(
    tab === "Questions" || (tab === "Answers" && !featuredOnly)
      ? { scope: tab === "Questions" ? "asked" : "answered", person: author }
      : null,
    revision,
    me,
  );
  const following = snapshot.contacts.some((p) => p.author === author);

  useEffect(() => {
    let active = true;
    fail("");
    readProfile(author)
      .then((p) => {
        if (!p) throw Error("Profile unavailable on this device.");
        if (active) setProfile(p);
      })
      .catch((e) => {
        if (active) fail(String(e));
      });
    if (!own)
      readProfile(me, null, true)
        .then((p) => {
          if (active) setMine(p);
        })
        .catch((e) => {
          if (active) report(String(e));
        });
    return () => {
      active = false;
    };
  }, [author, me, version]);
  useEffect(() => {
    let active = true;
    failGraph("");
    invoke<Connections>("profile_connections", { author })
      .then((g) => {
        if (active) setGraph(g);
      })
      .catch((e) => {
        if (active) failGraph(String(e));
      });
    return () => {
      active = false;
    };
  }, [author, version, following]);
  useEffect(() => {
    if (!copied) return;
    const t = window.setTimeout(() => copiedKey(false), 1800);
    return () => clearTimeout(t);
  }, [copied]);
  async function more() {
    if (!profile?.next || loading) return;
    load(true);
    failMore("");
    try {
      const page = await readProfile(author, profile.next);
      setProfile((prev) =>
        prev === profile
          ? {
              ...prev,
              posts: [
                ...new Map(
                  [...prev.posts, ...page.posts].map((p) => [rootOf(p), p]),
                ).values(),
              ],
              next: page.next,
            }
          : prev,
      );
    } catch (e) {
      failMore(String(e));
    } finally {
      load(false);
    }
  }
  const pagination = profile?.next && (
    <>
      {moreError && <p role="alert">{moreError}</p>}
      <Button disabled={loading} onClick={more}>
        {loading ? "Loading…" : "Load older posts"}
      </Button>
    </>
  );
  const name =
    (own
      ? snapshot.name
      : profile?.name ||
        location.name ||
        known.find(([id]) => id === author)?.[1]) || short(author);
  const site = webUrl(profile?.url);
  const interests = profile?.interests ?? [];
  const topics = new Set(mine?.interests.map(keyOf));
  const shared = interests.filter((t) => topics.has(keyOf(t)));
  const counts = comparison.data?.comparison;
  const answeredTogether = counts
    ? counts.same + counts.different + counts.written
    : 0;
  const mutuals = graph?.mutuals;
  const conversationStarter = comparison.data?.items.find(
    (q) => answer(q, author) && !answer(q, me),
  );
  const highlighted = profile?.featured ?? [];
  const featuredAnswers = featured.data?.items ?? [];
  const recentPosts =
    profile?.posts.filter(
      (p) => !highlighted.some((f) => f.id === rootOf(p)),
    ) ?? [];
  const tryAgain = (
    <button className="profile-link" onClick={() => retry((v) => v + 1)}>
      Retry
    </button>
  );
  function compare() {
    select("All");
    choose("Compare");
  }

  return (
    <div className="profile-page" data-theme={profile?.theme ?? "dusk"}>
      <ProfileCover theme={profile?.theme ?? "dusk"} author={author} />
      <div className="profile-info">
        <div className="profile-actions">
          <Seal id={author} />
          {own ? (
            <>
              <Button
                data-tip="Account settings"
                aria-label="Account settings"
                onClick={() => choose("Account")}
              >
                <Settings2 />
              </Button>
              <Button disabled={!canEdit} onClick={() => show("edit")}>
                <Pencil />
                Edit profile
              </Button>
            </>
          ) : (
            <>
              {connect && (
                <Button
                  data-tip="Connect privately"
                  aria-label="Connect privately"
                  onClick={() => connect(author, name)}
                >
                  <MessagesSquare />
                </Button>
              )}
              <Follow
                author={author}
                name={name}
                following={following}
                refresh={refresh}
                report={report}
              />
            </>
          )}
        </div>
        <div className="profile-name">
          <h2>{name}</h2>
          {graph?.follows_you && <small>Follows you</small>}
          <button
            className="profile-key"
            title={author}
            aria-expanded={showKey}
            onClick={() => reveal(!showKey)}
          >
            {short(author)}
          </button>
        </div>
        {showKey && (
          <div className="profile-signature">
            <code>{author}</code>
            <Button
              variant="ghost"
              onClick={async () => {
                try {
                  await navigator.clipboard.writeText(author);
                  copiedKey(true);
                } catch {
                  report("Select the signing key to copy it manually.");
                }
              }}
            >
              {copied ? <Check /> : <Copy />}
              {copied ? "Copied" : "Copy key"}
            </Button>
          </div>
        )}
        {error && (
          <p role="alert">
            {error} {tryAgain}
          </p>
        )}
        {!error && !profile && <p role="status">Loading profile…</p>}
        {profile?.bio && <p className="profile-bio">{profile.bio}</p>}
        {site?.protocol === "https:" && (
          <a
            className="profile-site"
            href={site.href}
            target="_blank"
            rel="noopener noreferrer"
          >
            <Link2 size={15} />
            {site.host}
            {site.pathname === "/" ? "" : site.pathname}
            <ArrowUpRight size={13} />
          </a>
        )}
        {graph && (
          <div className="profile-counts">
            {(Object.keys(lists) as List[]).map((k) => (
              <button
                key={k}
                onClick={() => show(k)}
                title={
                  graph[k] === null
                    ? "Following list not shared"
                    : k === "followers"
                      ? "Public follows known on this device"
                      : k === "mutuals"
                        ? own
                          ? "People who follow you back"
                          : "People you both follow"
                        : own
                          ? "Your local follows"
                          : "Shared following list"
                }
              >
                {k === "mutuals" && !!mutuals?.length && (
                  <span>
                    {mutuals.slice(0, 3).map((p) => (
                      <Seal key={p.author} id={p.author} />
                    ))}
                  </span>
                )}
                {graph[k] === null ? (
                  <LockKeyhole aria-label="Not shared" />
                ) : (
                  <b>{graph[k].length.toLocaleString()}</b>
                )}
                {graph[k]?.length === 1 && k !== "following"
                  ? lists[k].slice(0, -1)
                  : lists[k]}
              </button>
            ))}
          </div>
        )}
        {graphError && (
          <p role="alert">
            {graphError} {tryAgain}
          </p>
        )}
        <nav
          className="profile-tabs"
          ref={navigation}
          aria-label="Profile sections"
        >
          {sections.map((k) => (
            <button
              key={k}
              aria-pressed={tab === k}
              onClick={() => (k === "Compare" ? compare() : choose(k))}
            >
              {k}
            </button>
          ))}
        </nav>
      </div>

      <div className="profile-body">
        {tab === "Overview" && (
          <>
            {own && profile && !profile.id && (
              <div className="profile-intro">
                <h3>Introduce yourself</h3>
                <p>
                  Choose a landscape, share what you’re working on and give
                  people a few places to start.
                </p>
                <Button onClick={() => show("edit")}>
                  Customize profile <ArrowRight />
                </Button>
              </div>
            )}
            <div className="profile-columns">
              <div>
                {!!highlighted.length && (
                  <section>
                    <h3>
                      <Star />
                      Showcase
                    </h3>
                    <div className="profile-showcase">
                      {highlighted.map((f) => (
                        <PostLink
                          key={f.id}
                          post={f.post}
                          caption={f.caption}
                          open={post}
                        />
                      ))}
                    </div>
                  </section>
                )}
                {!!featuredAnswers.length && (
                  <section>
                    <h3>
                      <MessageCircleQuestion />
                      Featured answers
                    </h3>
                    {featuredAnswers.slice(0, 3).map((q) => (
                      <PromptLink
                        key={q.post.id}
                        q={q}
                        author={author}
                        open={question}
                      />
                    ))}
                    {(featured.data?.total ?? 0) > 3 && (
                      <button
                        className="profile-link"
                        onClick={() => {
                          feature(true);
                          choose("Answers");
                        }}
                      >
                        All featured answers <ArrowRight />
                      </button>
                    )}
                  </section>
                )}
                {featured.error && <PageEnd pages={featured} noun="answers" />}
                {!!recentPosts.length && (
                  <section>
                    <h3>
                      Recent posts
                      <button
                        className="profile-link"
                        onClick={() => choose("Posts")}
                      >
                        All posts <ArrowRight />
                      </button>
                    </h3>
                    {recentPosts.slice(0, 3).map((p) => (
                      <PostLink key={p.id} post={p} open={post} />
                    ))}
                  </section>
                )}
                {!featured.pending &&
                  !featured.error &&
                  !featuredAnswers.length &&
                  profile &&
                  !profile.posts.length &&
                  !highlighted.length && (
                    <section>
                      <h3>Questions & answers</h3>
                      <p>
                        {own
                          ? "When answering a question, choose “Feature on my profile” to show it here."
                          : "No featured answers or public posts on this device yet."}
                      </p>
                      <button
                        className="profile-link"
                        onClick={() =>
                          own ? question({ queue: true }) : choose("Answers")
                        }
                      >
                        {own ? "Answer questions" : "See answers"}
                        <ArrowRight />
                      </button>
                    </section>
                  )}
              </div>
              <aside aria-label="About">
                {profile?.now && (
                  <section>
                    <h3>Right now</h3>
                    <p>{profile.now}</p>
                  </section>
                )}
                {!!interests.length && (
                  <section>
                    <h3>Interests</h3>
                    <div className="profile-topics">
                      {interests.map((t) => (
                        <span key={t} data-shared={topics.has(keyOf(t))}>
                          {topics.has(keyOf(t)) && (
                            <UsersRound
                              size={13}
                              aria-label="Shared interest"
                            />
                          )}
                          {t}
                        </span>
                      ))}
                    </div>
                  </section>
                )}
                {!own &&
                  counts &&
                  (answeredTogether > 0 || counts.only_one > 0) && (
                    <section>
                      <h3>You &amp; {name}</h3>
                      <button className="profile-similar" onClick={compare}>
                        {answeredTogether > 0 ? (
                          <>
                            <span className="q-spectrum" aria-hidden>
                              <span
                                data-kind="Same"
                                style={{ flex: counts.same }}
                                hidden={!counts.same}
                              />
                              <span
                                data-kind="Different"
                                style={{ flex: counts.different }}
                                hidden={!counts.different}
                              />
                              <span
                                style={{ flex: counts.written }}
                                hidden={!counts.written}
                              />
                            </span>
                            <span>
                              {counts.same} same · {counts.different} different
                              · {counts.written} written
                            </span>
                          </>
                        ) : (
                          <span>No questions answered together yet.</span>
                        )}
                        <span className="profile-link">
                          {answeredTogether
                            ? "Compare answers"
                            : "See open questions"}{" "}
                          <ArrowRight />
                        </span>
                      </button>
                    </section>
                  )}
                {conversationStarter && (
                  <section>
                    <h3>Answer this too</h3>
                    <button
                      className="profile-starter"
                      onClick={() =>
                        question({ id: conversationStarter.post.id })
                      }
                    >
                      {conversationStarter.prompt.prompt}
                      <ArrowUpRight />
                    </button>
                  </section>
                )}
                {own && website}
              </aside>
            </div>
          </>
        )}
        {tab === "Posts" && (
          <>
            <button className="profile-link" onClick={() => feed(author)}>
              Open in feed with replies <ArrowUpRight />
            </button>
            {profile && !profile.posts.length && !profile.next && (
              <p>No public posts on this device yet.</p>
            )}
            {profile?.posts.map((p) => (
              <PostLink key={p.id} post={p} open={post} />
            ))}
            {pagination}
          </>
        )}
        {tab === "Answers" && (
          <>
            <button
              className="profile-link"
              aria-pressed={featuredOnly}
              onClick={() => feature(!featuredOnly)}
            >
              <Star />
              {featuredOnly ? "Show all answers" : "Featured only"}
            </button>
            <QuestionList
              pages={featuredOnly ? featured : history}
              author={author}
              open={question}
            />
          </>
        )}
        {tab === "Questions" && (
          <>
            {own && (
              <button
                className="profile-link"
                onClick={() => question({ ask: true })}
              >
                Ask a question <ArrowRight />
              </button>
            )}
            <QuestionList pages={history} open={question} />
          </>
        )}
        {tab === "Compare" && !own && (
          <>
            {mine && !!(interests.length + mine.interests.length) && (
              <section className="profile-overlap">
                <h3>Interests</h3>
                {(
                  [
                    ["In common", shared],
                    [
                      "Only on yours",
                      mine.interests.filter(
                        (t) => !shared.some((s) => keyOf(s) === keyOf(t)),
                      ),
                    ],
                    [
                      "Only on theirs",
                      interests.filter((t) => !topics.has(keyOf(t))),
                    ],
                  ] as const
                ).map(([label, values]) => (
                  <div key={label}>
                    <span>{label}</span>
                    {values.join(" · ") || "None listed"}
                  </div>
                ))}
              </section>
            )}
            <SuggestedReading
              author={author}
              name={name}
              bookmarks={bookmarks}
              open={post}
            />
            <div className="questions profile-comparison">
              <Compare
                counts={counts}
                filter={filter}
                choose={select}
                items={comparison.data?.items ?? []}
                me={me}
                other={author}
                name={name}
                open={(id) => question({ id })}
              />
              <PageEnd pages={comparison} noun="comparisons" />
            </div>
          </>
        )}
        {tab === "Interests" && own && (
          <InterestStudio
            bookmarks={bookmarks}
            canEdit={canEdit}
            open={post}
            review={(labels) => {
              setSuggestions(labels);
              show("edit");
            }}
          />
        )}
        {tab === "Account" && own && children}
      </div>
      {dialog && dialog !== "edit" && graph && (
        <People
          section={dialog}
          connections={graph}
          own={own}
          close={() => show(undefined)}
          visit={visit}
        />
      )}
      {dialog === "edit" && own && profile && (
        <ProfileEditor
          author={author}
          name={snapshot.name}
          profile={profile}
          contacts={graph?.following}
          pagination={pagination}
          suggestions={suggestions}
          close={closeEditor}
          saved={(p) => {
            closeEditor();
            setProfile(p);
            choose("Overview");
            notice("Profile published as a signed public post.");
            published();
            void refresh().catch((e) => report(String(e)));
          }}
        />
      )}
    </div>
  );
}
