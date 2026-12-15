import { useEffect, useState, type ReactNode } from "react";
import { invoke } from "@tauri-apps/api/core";
import { RefreshCw, Search } from "lucide-react";
import { Button } from "./components/ui";
import type { Post } from "./types";
import "./tracker-communities.css";

type Tracker = {
  community: string;
  origin: string;
  key: string;
  description: string;
  required_tag: string | null;
  members_only: boolean;
  content: boolean;
};
type Feed = { subscription: Tracker; posts: Post[] };
type Publication = {
  cached: boolean;
  submitted: boolean;
  error: string | null;
};
const defaultUrl = "https://tracker.mdt.sh";
const address = ({ origin, community }: Tracker) => ({ origin, community });
const id = ({ origin, community }: Tracker) =>
  origin.replace(/\/$/, "") + "/" + community;
const sameScope = (saved: Tracker, candidate: Tracker) =>
  saved.key === candidate.key &&
  saved.content === candidate.content &&
  saved.members_only === candidate.members_only &&
  saved.required_tag === candidate.required_tag;

function TrackerCard({
  tracker,
  children,
}: {
  tracker: Tracker;
  children: ReactNode;
}) {
  return (
    <article className="tracker-card">
      <div className="tracker-line">
        <h4>{tracker.community}</h4>
        <span className="pill">
          {tracker.content ? "Public feed" : "Witness only"}
        </span>
        {tracker.members_only && (
          <span className="pill">Member posts only</span>
        )}
        {tracker.required_tag && (
          <span className="tracker-tag">#{tracker.required_tag}</span>
        )}
      </div>
      <code dir="ltr">{tracker.origin}</code>
      {tracker.description && <p dir="auto">{tracker.description}</p>}
      {children}
    </article>
  );
}

function PublicPosts({ posts, subscription }: Feed) {
  if (!subscription.content)
    return (
      <p role="status">The key matches. This tracker only witnesses posts.</p>
    );
  if (!posts.length) return <p role="status">No verified public posts yet.</p>;
  return (
    <div className="tracker-posts">
      <small role="status">
        {posts.length} verified {posts.length === 1 ? "post" : "posts"} ·
        Read-only
      </small>
      {posts.map(({ id, metadata, body }) => (
        <details key={id}>
          <summary>
            <strong>
              <bdi>{metadata.name || metadata.author.slice(0, 12)}</bdi>
            </strong>{" "}
            <small>
              {new Date(metadata.created_at * 1000).toLocaleString()}
            </small>
            <span dir="auto">{body || "Attachments only"}</span>
          </summary>
          <code>{metadata.author}</code>
          <div dir="auto">{body}</div>
          {!!metadata.attachments.length && (
            <small>Attachments are omitted from this preview.</small>
          )}
        </details>
      ))}
    </div>
  );
}

function SharePost({
  tracker,
  busy,
  run,
}: {
  tracker: Tracker;
  busy: string;
  run: (
    action: string,
    task: () => Promise<void>,
    target: string,
  ) => Promise<void>;
}) {
  const [value, setValue] = useState("");
  const [post, setPost] = useState<Post>();
  const [result, setResult] = useState<Publication>();
  const target = id(tracker);
  const reviewing = "review:" + target;
  const sending = "send:" + target;

  function review() {
    void run(
      reviewing,
      async () => {
        const preview = await invoke<Post>("tracker_publish_preview", {
          id: value.trim(),
        });
        setPost(preview);
      },
      target,
    );
  }

  function send() {
    if (!post) return;
    void run(
      sending,
      async () => {
        const status = await invoke<Publication>("tracker_publish", {
          ...address(tracker),
          id: post.id,
        });
        setPost(undefined);
        setValue("");
        setResult(status);
      },
      target,
    );
  }

  return (
    <details>
      <summary>Share a public post</summary>
      {post ? (
        <>
          <code>{post.id}</code>
          <div className="tracker-preview" dir="auto">
            {post.body || "Attachments only"}
            {!!post.metadata.attachments.length && (
              <p>
                Includes metadata for{" "}
                {post.metadata.attachments
                  .map((attachment) => attachment.name)
                  .join(", ")}
              </p>
            )}
          </div>
          <p>
            Send this signed public post to <strong>{tracker.community}</strong>{" "}
            at {tracker.origin} for witnessing?{" "}
            {tracker.content &&
              "This also authorizes a public copy on the tracker. "}
            No media files are uploaded. One witness alone cannot establish a
            quorum.
          </p>
          <div className="tracker-line">
            <Button variant="primary" disabled={!!busy} onClick={send}>
              {busy === sending ? "Sending…" : "Send post"}
            </Button>
            <Button disabled={!!busy} onClick={() => setPost(undefined)}>
              Cancel
            </Button>
          </div>
        </>
      ) : (
        <>
          <p>
            Copy the post ID from Details &amp; history on one of your published
            posts.
          </p>
          <div className="tracker-line">
            <input
              aria-label="Public post ID"
              placeholder="Post ID"
              value={value}
              disabled={!!busy}
              autoCapitalize="none"
              spellCheck={false}
              onChange={(e) => {
                setValue(e.target.value);
                setResult(undefined);
              }}
            />
            <Button
              disabled={!!busy || !/^[a-f0-9]{64}$/.test(value.trim())}
              onClick={review}
            >
              {busy === reviewing ? "Loading…" : "Review post"}
            </Button>
          </div>
          {result && (
            <p role={result.error ? "alert" : "status"}>
              {result.cached && "Public copy cached. "}
              {result.submitted &&
                "Submitted to one witness. Confirmation is pending. "}
              {result.error}
            </p>
          )}
        </>
      )}
    </details>
  );
}

export function TrackerCommunities({
  configuredUrl,
}: {
  configuredUrl?: string;
}) {
  const [saved, setSaved] = useState<Tracker[]>();
  const [url, setUrl] = useState<string>();
  const [results, setResults] = useState<Tracker[]>();
  const [feed, setFeed] = useState<Feed>();
  const [busy, setBusy] = useState("");
  const [error, setError] = useState<{ target?: string; message: string }>();
  const pins = new Map(saved?.map((tracker) => [id(tracker), tracker]));
  const candidates = results?.filter((tracker) => {
    const pin = pins.get(id(tracker));
    return !pin || !sameScope(pin, tracker);
  });

  // Opening the network panel only reads the current profile's subscription list.
  useEffect(() => {
    let active = true;
    void invoke<Tracker[]>("tracker_subscriptions")
      .then((value) => {
        if (active) setSaved(value);
      })
      .catch((err) => {
        if (active) setError({ message: String(err) });
      });
    return () => {
      active = false;
    };
  }, []);

  async function run(
    action: string,
    task: () => Promise<void>,
    target?: string,
  ) {
    setBusy(action);
    setError(undefined);
    try {
      await task();
    } catch (err) {
      setError({ target, message: String(err) });
    } finally {
      setBusy("");
    }
  }

  function editUrl(value?: string) {
    setError(undefined);
    setResults(undefined);
    setUrl(value);
  }

  function subscribe(tracker: Tracker) {
    void run(
      "subscribe:" + id(tracker),
      async () => {
        const subscription = await invoke<Tracker>("tracker_subscribe", {
          ...address(tracker),
          key: tracker.key,
        });
        setSaved((list) => [subscription, ...(list ?? [])]);
      },
      "candidate:" + id(tracker),
    );
  }

  function unsubscribe(tracker: Tracker) {
    void run(
      "unsubscribe",
      async () => {
        await invoke("tracker_unsubscribe", address(tracker));
        setSaved((list) => list?.filter((item) => id(item) !== id(tracker)));
        if (feed && id(feed.subscription) === id(tracker)) setFeed(undefined);
      },
      id(tracker),
    );
  }

  function refresh(tracker: Tracker) {
    void run(
      id(tracker),
      async () => {
        setFeed(undefined);
        const value = await invoke<Feed>("tracker_refresh", address(tracker));
        setSaved((list) =>
          list?.map((item) =>
            id(item) === id(tracker) ? value.subscription : item,
          ),
        );
        setFeed(value);
      },
      id(tracker),
    );
  }

  return (
    <section
      className="tracker-communities"
      aria-labelledby="tracker-heading"
      aria-busy={!!busy}
    >
      <div className="tracker-line">
        <h3 id="tracker-heading">Community trackers</h3>
        <Button
          aria-expanded={url !== undefined}
          disabled={!!busy || !saved}
          onClick={() =>
            editUrl(url === undefined ? configuredUrl || defaultUrl : undefined)
          }
        >
          {url === undefined ? (
            <>
              <Search aria-hidden />
              Browse trackers
            </>
          ) : (
            "Hide directory"
          )}
        </Button>
      </div>
      <p>
        Save trackers to this profile and read public posts on demand.
        Subscribing never sends your posts or changes your witness policy.
      </p>
      {url !== undefined && (
        <form
          onSubmit={(event) => {
            event.preventDefault();
            if (busy || !url.trim()) return;
            void run("browse", async () => {
              setResults(undefined);
              setResults(
                await invoke<Tracker[]>("tracker_discover", {
                  origin: url.trim(),
                }),
              );
            });
          }}
        >
          <div className="tracker-line">
            <label htmlFor="tracker-origin">Tracker URL</label>
            {url !== defaultUrl && (
              <Button
                type="button"
                variant="ghost"
                disabled={!!busy}
                onClick={() => editUrl(defaultUrl)}
              >
                Use default
              </Button>
            )}
          </div>
          <div className="tracker-line">
            <input
              id="tracker-origin"
              type="url"
              value={url}
              placeholder={defaultUrl}
              spellCheck={false}
              autoCapitalize="none"
              disabled={!!busy}
              onChange={(event) => editUrl(event.target.value)}
            />
            <Button
              type="submit"
              variant="primary"
              disabled={!!busy || !url.trim()}
            >
              {busy === "browse" ? "Searching…" : "Find communities"}
            </Button>
          </div>
          {results?.length === 0 && (
            <p role="status">
              No communities listed here. Try another tracker.
            </p>
          )}
          {results && candidates && results.length > 0 && (
            <small role="status">
              {results.length} listed · {results.length - candidates.length}{" "}
              already subscribed
            </small>
          )}
        </form>
      )}
      {candidates?.map((tracker) => {
        const current = pins.get(id(tracker));
        return (
          <TrackerCard tracker={tracker} key={id(tracker)}>
            {current ? (
              <>
                <p role="alert">
                  {current.key === tracker.key
                    ? "The tracker’s posting rules or feed have changed."
                    : "This key differs from your saved key."}{" "}
                  Verify the change with the community before unsubscribing.
                </p>
                {current.key !== tracker.key && <code>{tracker.key}</code>}
              </>
            ) : (
              <details>
                <summary>Review tracker key</summary>
                <p>
                  Compare this key with one shared directly by the community.
                  Subscribing contacts the tracker above and saves this key for
                  future checks.
                </p>
                <code>{tracker.key}</code>
                <Button
                  variant="primary"
                  disabled={!!busy}
                  onClick={() => subscribe(tracker)}
                >
                  {busy === "subscribe:" + id(tracker)
                    ? "Subscribing…"
                    : "Subscribe"}
                </Button>
              </details>
            )}
            {error?.target === "candidate:" + id(tracker) && (
              <p role="alert">{error.message}</p>
            )}
          </TrackerCard>
        );
      })}
      {error && !error.target && <p role="alert">{error.message}</p>}
      {!saved &&
        (error ? (
          <Button
            disabled={!!busy}
            onClick={() =>
              run("load", async () =>
                setSaved(await invoke<Tracker[]>("tracker_subscriptions")),
              )
            }
          >
            Retry loading subscriptions
          </Button>
        ) : (
          <small role="status">Loading subscriptions…</small>
        ))}
      {!!saved?.length && <h4>Subscriptions · {saved.length}</h4>}
      {saved?.map((tracker) => {
        const visible = feed && id(feed.subscription) === id(tracker);
        return (
          <TrackerCard tracker={tracker} key={id(tracker)}>
            <div className="tracker-line">
              <Button disabled={!!busy} onClick={() => refresh(tracker)}>
                <RefreshCw aria-hidden />
                {busy === id(tracker)
                  ? "Checking…"
                  : !tracker.content
                    ? "Check key"
                    : visible
                      ? "Refresh"
                      : "View posts"}
              </Button>
              {visible && (
                <Button variant="ghost" onClick={() => setFeed(undefined)}>
                  Hide
                </Button>
              )}
            </div>
            <SharePost tracker={tracker} busy={busy} run={run} />
            <details>
              <summary>Manage subscription</summary>
              <p>Unsubscribing removes this saved key from your profile.</p>
              <code>{tracker.key}</code>
              <Button disabled={!!busy} onClick={() => unsubscribe(tracker)}>
                Unsubscribe
              </Button>
            </details>
            {error?.target === id(tracker) && (
              <p role="alert">{error.message}</p>
            )}
            {visible && <PublicPosts {...feed} />}
          </TrackerCard>
        );
      })}
    </section>
  );
}
