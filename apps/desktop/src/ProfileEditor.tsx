import { useEffect, useRef, useState, type ReactNode } from "react";
import { ArrowDown, ArrowUp, Check, Globe2, Plus, Trash2 } from "lucide-react";
import { Sheet } from "./FeedTools";
import { Button } from "./components/ui";
import { plain } from "./relations";
import { publishProfile, rootOf, type PublicProfile } from "./publicProfile";
import { ProfileCover } from "./ProfileCover";
import type { Snapshot } from "./types";

const panels = ["About", "Showcase", "Sharing"] as const;
export function ProfileEditor({
  author,
  name,
  profile,
  contacts,
  suggestions,
  pagination,
  saved,
  close,
}: {
  author: string;
  name: string;
  profile: PublicProfile;
  contacts?: Snapshot["contacts"] | null;
  suggestions: string[];
  pagination: ReactNode;
  saved: (p: PublicProfile) => void;
  close: () => void;
}) {
  const [tab, select] = useState<(typeof panels)[number]>("About");
  const [bio, setBio] = useState(profile.bio);
  const [now, setNow] = useState(profile.now);
  const [url, setUrl] = useState(profile.url);
  const [theme, setTheme] = useState(profile.theme);
  // The only private information entering a public draft is the set of
  // labels the user explicitly chose for review. No scores or evidence.
  const [topics, setTopics] = useState(
    [...profile.interests, ...suggestions].join(", "),
  );
  const topicInput = useRef<HTMLTextAreaElement>(null);
  useEffect(() => {
    if (suggestions.length) {
      topicInput.current?.focus({ preventScroll: true });
      topicInput.current?.scrollIntoView({ block: "center" });
    }
  }, [suggestions]);
  const [featured, setFeatured] = useState(profile.featured);
  const [query, search] = useState("");
  const [busy, lock] = useState(false);
  const [error, fail] = useState("");
  // Consent covers exactly the reviewed set. A new follow must never leak when
  // someone returns later to update just their bio.
  const current = contacts?.map((p) => p.author).sort();
  const same = JSON.stringify(profile.following) === JSON.stringify(current);
  const [choice, share] = useState<string[] | null>();
  const disclose =
    choice === undefined ? (same ? profile.following : null) : choice;
  const removingList = profile.following !== null && disclose === null;
  const matches = profile.posts.filter(
    (p) =>
      !featured.some((f) => f.id === rootOf(p)) &&
      plain(p).toLowerCase().includes(query.trim().toLowerCase()),
  );
  function move(index: number, step: number) {
    const next = featured.slice();
    next.splice(index + step, 0, ...next.splice(index, 1));
    setFeatured(next);
  }
  async function publish() {
    if (busy) return;
    fail("");
    lock(true);
    try {
      saved(
        await publishProfile(
          {
            bio: bio.trim(),
            now: now.trim(),
            url: url.trim(),
            theme,
            interests: topics
              .split(/[,\n]/)
              .map((s) => s.trim())
              .filter(Boolean),
            featured,
            following: disclose,
          },
          profile.id,
        ),
      );
    } catch (e) {
      fail(String(e));
    } finally {
      lock(false);
    }
  }
  return (
    <Sheet
      title="Edit profile"
      close={() => {
        if (!busy) close();
      }}
    >
      <div className="profile-editor" data-theme={theme}>
        <fieldset disabled={busy}>
          <nav className="profile-tabs" aria-label="Edit profile sections">
            {panels.map((k) => (
              <button
                key={k}
                aria-pressed={tab === k}
                onClick={() => select(k)}
              >
                {k}
              </button>
            ))}
          </nav>
          <div className="profile-fields" key={tab}>
            {tab === "About" && (
              <>
                <div>
                  <h3>Landscape</h3>
                  <div className="profile-landscapes">
                    {(["dusk", "meadow", "ember", "iris"] as const).map((t) => (
                      <button
                        key={t}
                        aria-pressed={theme === t}
                        onClick={() => setTheme(t)}
                      >
                        <ProfileCover author={author} theme={t} />
                        <span>
                          {t}
                          {theme === t && <Check />}
                        </span>
                      </button>
                    ))}
                  </div>
                </div>
                <label>
                  Bio <small>{bio.length} / 320</small>
                  <textarea
                    aria-label="Bio"
                    value={bio}
                    rows={2}
                    maxLength={320}
                    placeholder="What should people know about you?"
                    onChange={(e) => setBio(e.target.value)}
                  />
                </label>
                <label>
                  Right now
                  <input
                    value={now}
                    maxLength={100}
                    placeholder="What’s holding your attention?"
                    onChange={(e) => setNow(e.target.value)}
                  />
                </label>
                <label>
                  Interests <small>Up to 8, separated by commas</small>
                  <textarea
                    ref={topicInput}
                    rows={Math.min(
                      8,
                      Math.max(1, Math.ceil(topics.length / 32)),
                    )}
                    value={topics}
                    placeholder="Cooking, live music, ecology"
                    onChange={(e) => setTopics(e.target.value)}
                  />
                </label>
                {!!suggestions.length && (
                  <p className="interest-disclosure">
                    These names become public when you publish. Your private
                    interest history stays on this device.
                  </p>
                )}
                <label>
                  Website
                  <input
                    type="url"
                    maxLength={2048}
                    value={url}
                    placeholder="https://"
                    onChange={(e) => setUrl(e.target.value)}
                  />
                </label>
              </>
            )}
            {tab === "Showcase" && (
              <>
                <div>
                  <h3>Featured posts · {featured.length} of 3</h3>
                  <p>
                    Choose public posts and add a personal introduction to each.
                    Feature answers separately when you answer a question.
                  </p>
                </div>
                {featured.map((f, i) => (
                  <div key={f.id} className="profile-selection">
                    <div>
                      <span>
                        {f.post
                          ? plain(f.post)
                          : "Post unavailable. Remove it to publish."}
                      </span>
                      <Button
                        aria-label="Move up"
                        disabled={!i}
                        onClick={() => move(i, -1)}
                      >
                        <ArrowUp />
                      </Button>
                      <Button
                        aria-label="Move down"
                        disabled={i === featured.length - 1}
                        onClick={() => move(i, 1)}
                      >
                        <ArrowDown />
                      </Button>
                      <Button
                        aria-label="Remove post"
                        onClick={() =>
                          setFeatured(featured.filter((item) => item !== f))
                        }
                      >
                        <Trash2 />
                      </Button>
                    </div>
                    <input
                      aria-label={"Caption " + (i + 1)}
                      placeholder="Why start here?"
                      maxLength={100}
                      value={f.caption}
                      onChange={(e) =>
                        setFeatured(
                          featured.map((item) =>
                            item === f
                              ? { ...item, caption: e.target.value }
                              : item,
                          ),
                        )
                      }
                    />
                  </div>
                ))}
                {featured.length < 3 && (
                  <div className="profile-picker">
                    <input
                      type="search"
                      value={query}
                      onChange={(e) => search(e.target.value)}
                      aria-label="Search loaded posts"
                      placeholder="Find a post in this list…"
                    />
                    {matches.map((post) => (
                      <button
                        key={post.id}
                        onClick={() =>
                          setFeatured([
                            ...featured,
                            { id: rootOf(post), caption: "", post },
                          ])
                        }
                      >
                        <Plus />
                        <span>{plain(post)}</span>
                      </button>
                    ))}
                    {!matches.length && (
                      <p>
                        {query
                          ? "No matches."
                          : "No more public posts here yet."}
                      </p>
                    )}
                    {pagination}
                  </div>
                )}
              </>
            )}
            {tab === "Sharing" && (
              <>
                <div>
                  <h3>Who you follow</h3>
                  <p>
                    Following someone is private by default. You can share a
                    snapshot so others can discover mutuals. Only public keys
                    are included.
                  </p>
                </div>
                <label className="profile-permission">
                  <input
                    type="checkbox"
                    disabled={!current || current.length > 1000}
                    checked={disclose !== null}
                    onChange={(e) =>
                      share(e.target.checked && current ? current : null)
                    }
                  />
                  Share my following list{" "}
                  {current && "(" + current.length + ")"}
                </label>
                {!current && <p>Your current list is unavailable.</p>}
                {current && current.length > 1000 && (
                  <p>Only lists of up to 1,000 people can be shared.</p>
                )}
                <p>
                  Changes to your follows stay on this device until you share an
                  updated list. Removing a list from your profile won’t erase
                  copies that others already saved.
                </p>
                {!!contacts?.length && (
                  <details>
                    <summary>Review accounts</summary>
                    {contacts.map((c) => (
                      <div className="profile-review" key={c.author}>
                        <strong>{c.name}</strong>
                        <code>{c.author}</code>
                      </div>
                    ))}
                  </details>
                )}
              </>
            )}
          </div>
          <footer>
            {error && <div role="alert">{error}</div>}
            {removingList && (
              <button
                className="profile-link"
                onClick={() => select("Sharing")}
              >
                This update removes the shared list from your profile. Review
                sharing →
              </button>
            )}
            <div>
              <p>
                <Globe2 size={15} />
                Signed public post by {name}
                {disclose && ` · ${disclose.length} follows included`}. Earlier
                versions may remain public.
              </p>
              <Button onClick={close}>Cancel</Button>
              <Button variant="primary" onClick={publish}>
                {busy ? "Publishing…" : "Publish profile"}
              </Button>
            </div>
          </footer>
        </fieldset>
      </div>
    </Sheet>
  );
}
