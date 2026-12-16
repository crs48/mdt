import React, { useState } from "react";
import { createRoot } from "react-dom/client";
import site from "../site.config.json";
import { examplePosts, exampleTime } from "./example-posts.js";
import { feedRules, rankFeed } from "./feed-rules.js";

function FeedLab() {
  const [preset, setPreset] = useState(
    Object.hasOwn(feedRules, site.defaultFeed) ? site.defaultFeed : "friends",
  );
  const [posts, setPosts] = useState(examplePosts);
  const [muted, setMuted] = useState([]);
  const [notice, setNotice] = useState("");
  const [hidden, setHidden] = useState({});
  const rule = feedRules[preset];
  const circleHidden = hidden[preset] ?? [];
  function setCircleHidden(ids) {
    setHidden((previous) => ({ ...previous, [preset]: ids }));
  }
  const visible = rankFeed(
    posts.filter(
      (post) => !muted.includes(post.author) && !circleHidden.includes(post.id),
    ),
    rule,
    exampleTime,
  );

  function changePost(post, changes, message) {
    setPosts((previous) =>
      previous.map((item) =>
        item.id === post.id ? { ...item, ...changes } : item,
      ),
    );
    setNotice(message);
  }

  return (
    <>
      <fieldset className="preset-picker">
        <legend>Feed rule</legend>
        {Object.entries(feedRules).map(([id, setting]) => (
          <label key={id}>
            <input
              type="radio"
              name="feed-rule"
              value={id}
              checked={preset === id}
              onChange={() => {
                setPreset(id);
                setNotice("");
              }}
            />
            <span>{id === "friends" ? site.name : setting.name}</span>
          </label>
        ))}
      </fieldset>
      <div className="lab-grid">
        <aside className="rule-card">
          <h3>Feed order</h3>
          <p>{rule.description}</p>
          <h3>Moderation example</h3>
          <p>{rule.moderation}</p>
          {circleHidden.map((id) => (
            <div key={id} className="moderation-entry">
              <p>
                Hidden in this circle: “
                {posts.find((post) => post.id === id).text}”<br />
                Reason: {rule.hostHideReason}.
              </p>
              <button
                className="plain"
                onClick={() => {
                  setCircleHidden(circleHidden.filter((item) => item !== id));
                  setNotice(
                    "The example post is visible in this circle again.",
                  );
                }}
              >
                Restore as host
              </button>
            </div>
          ))}
          <h3>Your view</h3>
          <p>
            Mute an example author to hide their posts across all three views.
          </p>
          {muted.map((author) => (
            <button
              className="plain"
              key={author}
              onClick={() => {
                setMuted(muted.filter((name) => name !== author));
                setNotice(author + " is visible again.");
              }}
            >
              Unmute {author}
            </button>
          ))}
          <button
            className="plain reset"
            onClick={() => {
              setMuted([]);
              setHidden({});
              setPosts(examplePosts);
              setNotice("The original example posts are back.");
            }}
          >
            Reset examples
          </button>
        </aside>
        <div>
          <ol className="feed-posts">
            {visible.map((post) => (
              <li key={post.id}>
                <div className="feed-meta">
                  <b>{post.author}</b>
                  <span>{(exampleTime - post.created) / 60_000} min ago</span>
                </div>
                <p>{post.text}</p>
                {preset === "salon" && post.positions.length > 0 && (
                  <ul className="reasons">
                    {post.positions.map((reason) => (
                      <li key={reason}>{reason}</li>
                    ))}
                  </ul>
                )}
                <div className="feed-meta">
                  <strong>
                    {rule.priority(post, exampleTime)
                      ? rule.reason
                      : "Time order"}
                  </strong>
                  <span>
                    {post.closed
                      ? "Closed"
                      : post.replies +
                        (post.replies === 1 ? " reply" : " replies")}
                  </span>
                </div>
                <div className="feed-actions">
                  {preset === "friends" &&
                    rule.priority(post, exampleTime) > 0 && (
                      <button
                        onClick={() =>
                          changePost(
                            post,
                            { replies: 1 },
                            "First reply added. The request is now in time order.",
                          )
                        }
                      >
                        Simulate first reply
                      </button>
                    )}
                  {preset === "oakland" &&
                    rule.priority(post, exampleTime) > 0 && (
                      <button
                        onClick={() =>
                          changePost(
                            post,
                            { closed: true },
                            "The organizer closed this example. It is now in time order.",
                          )
                        }
                      >
                        {post.kind === "request"
                          ? "Mark fulfilled"
                          : "Close invitation"}
                      </button>
                    )}
                  {rule.hostHideReason && (
                    <button
                      onClick={() => {
                        setCircleHidden([...circleHidden, post.id]);
                        setNotice(
                          "Hidden in this circle. The host’s reason appears under Moderation example.",
                        );
                      }}
                    >
                      Hide as host
                    </button>
                  )}
                  <button
                    onClick={() => {
                      setMuted([...muted, post.author]);
                      setNotice(post.author + " is muted in your view.");
                    }}
                  >
                    Mute {post.author}
                  </button>
                </div>
              </li>
            ))}
          </ol>
          {!visible.length && (
            <p>
              No example posts are visible. Restore a post, unmute an author, or
              reset the examples.
            </p>
          )}
          <p className="hint" role="status">
            {notice}
          </p>
        </div>
      </div>
    </>
  );
}

createRoot(document.getElementById("feed-lab")).render(<FeedLab />);
