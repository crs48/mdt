import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ChevronRight, LockKeyhole } from "lucide-react";
import { Seal } from "./FeedTools";
import { plain } from "./relations";
import type { InterestComparison } from "./interests";
import type { Post } from "./types";
import "./interestPicks.css";

type Picks = Pick<InterestComparison, "recommendations"> & { topics: string[] };

export function InterestPicks({
  posts,
  bookmarks,
  visit,
  open,
  manage,
}: {
  posts: Post[];
  bookmarks: string[];
  visit: (author: string, name?: string) => void;
  open: (post: Post) => void;
  manage: () => void;
}) {
  const [expanded, toggle] = useState(false);
  const [topic, choose] = useState("");
  const [data, setData] = useState<Picks>();
  const [error, setError] = useState(false);
  // Feed snapshots are refreshed periodically. Recompute only when the
  // posts in view or private preferences change, and only on request.
  const ids = posts.slice(0, 128).map((p) => p.id);
  useEffect(() => {
    if (!expanded) return;
    let current = true;
    setError(false);
    setData(undefined);
    void invoke<Picks>("interest_picks", {
      ids,
      bookmarks,
      topic: topic || null,
    })
      .then((picks) => {
        if (!current) return;
        if (topic && !picks.topics.includes(topic)) choose("");
        else setData(picks);
      })
      .catch(() => current && setError(true));
    return () => {
      current = false;
    };
  }, [expanded, topic, JSON.stringify(ids), JSON.stringify(bookmarks)]);

  return (
    <section className="interest-picks">
      <header>
        <button
          aria-label="Interest picks"
          aria-expanded={expanded}
          onClick={() => toggle(!expanded)}
        >
          <ChevronRight size={15} /> Interest picks
        </button>
        {expanded ? (
          <button onClick={manage}>Manage interests</button>
        ) : (
          <span>
            <LockKeyhole size={12} /> Only you
          </span>
        )}
      </header>
      {expanded && (
        <>
          {error ? (
            <p role="alert">Couldn’t load picks. Close and reopen to retry.</p>
          ) : !data ? (
            <p role="status">Checking this feed on your device…</p>
          ) : (
            <>
              <div className="picks-filter">
                <span>
                  {posts.length > ids.length
                    ? `First ${ids.length} of ${posts.length} posts`
                    : `From ${ids.length} loaded ${ids.length === 1 ? "post" : "posts"}`}{" "}
                  · Private
                </span>
                {!!data.topics.length && (
                  <select
                    aria-label="Filter picks by interest"
                    value={topic}
                    onChange={(e) => choose(e.target.value)}
                  >
                    <option value="">All interests</option>
                    {data.topics.map((t) => (
                      <option key={t}>{t}</option>
                    ))}
                  </select>
                )}
              </div>
              {!data.recommendations.length && (
                <p>
                  {data.topics.length
                    ? ids.length < 128
                      ? "No matches here yet. Load more posts or try another interest."
                      : "No matches in the first 128 posts. Try another interest."
                    : "Add an interest to your profile or explore more posts to get suggestions."}
                </p>
              )}
              {data.recommendations.map(({ post, interests }) => (
                <div key={post.id} className="picks-row">
                  <button
                    className="interest-picks-author"
                    onClick={() =>
                      visit(post.metadata.author, post.metadata.name)
                    }
                  >
                    <Seal id={post.metadata.author} />
                    {post.metadata.name || post.metadata.author.slice(0, 8)}
                  </button>
                  <button className="picks-open" onClick={() => open(post)}>
                    <span>{plain(post).slice(0, 220)}</span>
                    <small>{interests.join(" · ")}</small>
                  </button>
                </div>
              ))}
            </>
          )}
        </>
      )}
    </section>
  );
}
