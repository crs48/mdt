import { useContext, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Button } from "./components/ui";
import { InviteAccount } from "./BlueskyInvites";
import "./invite-requests.css";

type Ask = {
  id: string;
  author: string;
  intro: string;
  handle?: string;
  to?: string;
  expires: number;
  link: string;
  relationship?: string;
  ready?: boolean;
  unavailable?: boolean;
};
type Sponsor = {
  did: string;
  handle: string;
  root: string;
  relationship?: string;
};
type Batch<T> = {
  rows: T[];
  next: number | null;
  failed: number;
  checked: number;
};
const request = <T,>(action: string, fields = {}) =>
  invoke<T>("network_request", {
    request: { method: "invite_request", operation: { action, ...fields } },
  });
const short = (key: string) => key.slice(0, 8) + "…" + key.slice(-6);
const change = () => window.dispatchEvent(new Event("mdt-community"));
const expiry = (row: Ask) => new Date(row.expires * 1000).toLocaleDateString();
const copy = async (text: string) => {
  await navigator.clipboard.writeText(text);
  return "Copied.";
};
const connect = async () => {
  await invoke("connect_social", { platform: "bluesky", handle: "" });
  change();
  return "Bluesky connected.";
};
function useJob() {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [note, setNote] = useState("");
  async function run(fn: () => Promise<string>) {
    if (busy) return;
    setBusy(true);
    setError("");
    setNote("");
    try {
      setNote(await fn());
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }
  return {
    busy,
    run,
    status: (
      <>
        {busy && <small role="status">Checking…</small>}
        {error && <p role="alert">{error}</p>}
        {note && <p role="status">{note}</p>}
      </>
    ),
  };
}
const cleanupKey = (author: string, did: string) =>
  "mdt:requests:" + author + ":" + did;
export function useCloseRequests(
  member: boolean,
  author?: string,
  did?: string,
) {
  useEffect(() => {
    if (!member || !author || !did) return;
    const key = cleanupKey(author, did);
    if (localStorage.getItem(key) !== "published") return;
    void request("withdraw")
      .then(() => localStorage.removeItem(key))
      .catch(() => {
        /* Network offers a manual retry. */
      });
  }, [member, author, did]);
}
const feedback = (r: Batch<unknown>) =>
  "Checked " +
  r.checked +
  " connections." +
  (r.failed ? " Couldn’t reach " + r.failed + " accounts in this batch." : "");
const merged = <T,>(a: T[], b: T[], key: (t: T) => string) =>
  Array.from(new Map([...a, ...b].map((row) => [key(row), row])).values());

export function RequestInvitation({
  author,
  review,
}: {
  author: string;
  review: (text: string) => void;
}) {
  const account = useContext(InviteAccount);
  const { busy, run, status } = useJob();
  const [intro, setIntro] = useState("");
  const [link, setLink] = useState("");
  const [handle, setHandle] = useState("");
  const [people, setPeople] = useState<Sponsor[]>([]);
  const [offset, setOffset] = useState<number | null>(0);
  const [mine, setMine] = useState<Ask[]>([]);
  const [mode, setMode] = useState<"friend" | "people" | "public">("friend");
  async function publish(target?: string) {
    if (!account) throw Error("Connect Bluesky first.");
    const row = await request<Ask>("publish", { target, intro });
    localStorage.setItem(cleanupKey(author, account.id), "published");
    const name = people.find((p) => p.did === target)?.handle;
    setMine((rows) => merged(rows, [{ ...row, handle: name }], (v) => v.id));
    return target
      ? "Request published. Send the link too if your friend doesn’t follow you."
      : "Request ready. Review your Bluesky draft before posting.";
  }
  return (
    <div className="ask-flow">
      <div className="ask-tabs" role="group" aria-label="Request method">
        {(
          [
            ["friend", "Ask a friend"],
            ["people", "Find people"],
            ["public", "Ask on Bluesky"],
          ] as const
        ).map(([key, title]) => (
          <Button
            key={key}
            variant={mode === key ? "secondary" : "ghost"}
            aria-pressed={mode === key}
            onClick={() => setMode(key)}
          >
            {title}
          </Button>
        ))}
      </div>
      <label>
        Introduction <small>Optional · {intro.length}/200</small>
        <input
          placeholder="What would you like to share?"
          value={intro}
          maxLength={200}
          onChange={(e) => {
            setIntro(e.target.value);
            setLink("");
          }}
        />
      </label>
      {mode === "friend" ? (
        <>
          <small>
            Send a signed request privately. The link contains your introduction
            and public MDT membership key. Anyone with it can read them. It
            expires after 30 days.
          </small>
          <Button
            disabled={busy}
            variant="primary"
            onClick={() =>
              run(async () => {
                const result = await request<Ask>("link", { intro });
                setLink(result.link);
                return "Your friend can paste this in Network → Invitations → Requests.";
              })
            }
          >
            Create request link
          </Button>
          {link && (
            <>
              <input
                aria-label="Signed request link"
                readOnly
                onFocus={(e) => e.target.select()}
                value={link}
              />
              <Button disabled={busy} onClick={() => run(() => copy(link))}>
                Copy request link
              </Button>
              <small>
                When your friend replies, paste their signed Markdown under “Use
                an offline invitation” below.
              </small>
            </>
          )}
        </>
      ) : (
        <>
          <small>
            Requests, introductions and recipient IDs are public on Bluesky.
            Requests expire after 30 days. MDT will clear this device’s active
            requests when you join. Public copies may remain.
          </small>
          {!account ? (
            <Button
              disabled={busy}
              variant="primary"
              onClick={() => run(connect)}
            >
              Connect Bluesky
            </Button>
          ) : (
            <>
              {mode === "people" ? (
                <>
                  <small>
                    Look for members who opened their inbox. Mutual follows
                    appear first. We check up to 100 accounts you follow, 16 at
                    a time.
                  </small>
                  <Button
                    disabled={busy}
                    onClick={() =>
                      run(async () => {
                        const batch = await request<Batch<Sponsor>>(
                          "connections",
                          { inbox: false, offset: offset ?? 0 },
                        );
                        setPeople((previous) =>
                          merged(
                            offset ? previous : [],
                            batch.rows,
                            (p) => p.did,
                          ),
                        );
                        setOffset(batch.next);
                        return (
                          feedback(batch) +
                          (batch.rows.length
                            ? ""
                            : " No open inboxes in this batch.")
                        );
                      })
                    }
                  >
                    {offset ? "Check more people" : "Find people I follow"}
                  </Button>
                  <form
                    onSubmit={(event) => {
                      event.preventDefault();
                      void run(async () => {
                        const person = await request<Sponsor>("search", {
                          handle: handle.trim(),
                        });
                        setPeople((previous) =>
                          merged([person], previous, (p) => p.did),
                        );
                        setHandle("");
                        return "";
                      });
                    }}
                  >
                    <input
                      aria-label="Search by Bluesky handle"
                      value={handle}
                      onChange={(e) => setHandle(e.target.value)}
                      placeholder="@friend.bsky.social"
                      spellCheck={false}
                      autoCapitalize="none"
                    />
                    <Button type="submit" disabled={busy || !handle.trim()}>
                      Find by handle
                    </Button>
                  </form>
                  {people.map((person) => (
                    <div className="ask-card" key={person.did}>
                      <strong>@{person.handle}</strong>
                      <small>
                        {person.relationship || "Verified account"} · Community{" "}
                        {short(person.root)}
                      </small>
                      <Button
                        disabled={
                          busy || mine.some((row) => row.to === person.did)
                        }
                        onClick={() => run(() => publish(person.did))}
                      >
                        Request invite
                      </Button>
                    </div>
                  ))}
                </>
              ) : (
                <Button
                  variant="primary"
                  disabled={busy}
                  onClick={() => run(() => publish())}
                >
                  Create public request
                </Button>
              )}
              <Button
                disabled={busy}
                onClick={() =>
                  run(async () => {
                    const rows = await request<Ask[]>("mine");
                    setMine(rows);
                    return rows.length
                      ? ""
                      : "No active requests on this device.";
                  })
                }
              >
                Check my requests
              </Button>
              {mine.map((row) => (
                <div className="ask-card" key={row.id}>
                  <strong>
                    {row.to
                      ? row.handle
                        ? "@" + row.handle
                        : short(row.to)
                      : "Public request"}
                  </strong>
                  {row.intro && <p>{row.intro}</p>}
                  <small>
                    {row.ready
                      ? "Invitation received"
                      : row.unavailable
                        ? "Couldn’t check this inbox"
                        : "Expires " + expiry(row)}
                  </small>
                  {row.ready && (
                    <Button
                      variant="primary"
                      onClick={() =>
                        run(async () => {
                          const response = await request<{ grant: string }>(
                            "mine",
                            { answer: row.id },
                          );
                          review(response.grant);
                          return "";
                        })
                      }
                      disabled={busy}
                    >
                      Review invitation
                    </Button>
                  )}
                  {!row.to && (
                    <Button
                      disabled={busy}
                      onClick={() =>
                        run(async () => {
                          await request("compose");
                          return "Review your post in Bluesky.";
                        })
                      }
                    >
                      Open Bluesky draft ↗
                    </Button>
                  )}
                  <Button
                    disabled={busy}
                    onClick={() => run(() => copy(row.link))}
                  >
                    Copy request link
                  </Button>
                  <Button
                    variant="ghost"
                    disabled={busy}
                    onClick={() =>
                      run(async () => {
                        await request("withdraw", { id: row.id });
                        setMine((prev) => prev.filter((x) => x.id !== row.id));
                        return "Request withdrawn.";
                      })
                    }
                  >
                    Withdraw
                  </Button>
                </div>
              ))}
              <Button
                disabled={busy}
                variant="ghost"
                onClick={() => run(connect)}
              >
                Reconnect Bluesky
              </Button>
            </>
          )}
        </>
      )}
      {status}
    </div>
  );
}

export function RequestInbox({
  author,
  available,
  pending,
  embedded = false,
}: {
  author: string;
  available: number;
  pending: string[];
  embedded?: boolean;
}) {
  const account = useContext(InviteAccount);
  const { busy, run, status } = useJob();
  const [enabled, setEnabled] = useState<boolean>();
  const [link, setLink] = useState("");
  const [rows, setRows] = useState<Ask[]>([]);
  const [answer, setAnswer] = useState("");
  const [offset, setOffset] = useState<number | null>(0);
  const storage = "mdt:dismissed-requests:" + author;
  const [dismissed, setDismissed] = useState<string[]>(() => {
    try {
      return JSON.parse(localStorage.getItem(storage) || "[]");
    } catch {
      return [];
    }
  });
  const [confirm, setConfirm] = useState("");
  const [cleanup, setCleanup] = useState(
    () =>
      !!account &&
      localStorage.getItem(cleanupKey(author, account.id)) === "published",
  );
  function hide(id: string) {
    const ids = [...dismissed, id].slice(-500);
    setDismissed(ids);
    localStorage.setItem(storage, JSON.stringify(ids));
  }
  async function scan() {
    const batch = await request<Batch<Ask>>("connections", {
      inbox: true,
      offset: offset ?? 0,
    });
    setRows((previous) =>
      merged(
        offset ? previous : previous.filter((r) => !r.relationship),
        batch.rows,
        (r) => r.id,
      ),
    );
    setOffset(batch.next);
    return (
      feedback(batch) + (batch.rows.length ? "" : " No requests in this batch.")
    );
  }
  const visible = rows.filter(
    (row) => !dismissed.includes(row.id) && row.expires * 1000 > Date.now(),
  );
  const title =
    "Invitation requests" + (visible.length ? " · " + visible.length : "");
  const inbox = (
    <div className="ask-flow invite-inbox">
      <form
        onSubmit={(e) => {
          e.preventDefault();
          void run(async () => {
            const row = await request<Ask>("review", {
              link: link.trim(),
              approve: false,
            });
            setRows((prev) => merged([row], prev, (r) => r.id));
            setLink("");
            return dismissed.includes(row.id)
              ? "You already dismissed this request."
              : "";
          });
        }}
      >
        <input
          placeholder="Paste a request link"
          aria-label="Request link"
          value={link}
          onChange={(e) => setLink(e.target.value)}
        />
        <Button disabled={busy || !link.trim()} type="submit">
          Review request
        </Button>
      </form>
      {embedded && <h3>Bluesky inbox</h3>}
      <small>
        Opening a public inbox lets others find you through Bluesky. It
        publishes your membership proof, including the endorsements and credits
        that support it.
      </small>
      <div className="ask-flow invite-inbox-actions">
        {!account ? (
          <Button disabled={busy} onClick={() => run(connect)}>
            Connect Bluesky
          </Button>
        ) : (
          <>
            {enabled === undefined ? (
              <Button
                disabled={busy}
                onClick={() =>
                  run(async () => {
                    const s = await request<{ enabled: boolean }>("inbox");
                    setEnabled(s.enabled);
                    return s.enabled
                      ? "Your public inbox is open."
                      : "Your public inbox is closed.";
                  })
                }
              >
                Check inbox settings
              </Button>
            ) : (
              <>
                {enabled && (
                  <Button disabled={busy} onClick={() => run(scan)}>
                    {offset
                      ? "Check more connections"
                      : "Check follows and followers"}
                  </Button>
                )}
                <Button
                  disabled={busy}
                  variant="ghost"
                  onClick={() =>
                    run(async () => {
                      await request("inbox", { enabled: !enabled });
                      setEnabled(!enabled);
                      return enabled
                        ? "Public inbox closed."
                        : "Public inbox open.";
                    })
                  }
                >
                  {enabled ? "Close public inbox" : "Open public inbox"}
                </Button>
              </>
            )}
            {cleanup && (
              <Button
                disabled={busy}
                onClick={() =>
                  run(async () => {
                    await request("withdraw");
                    localStorage.removeItem(cleanupKey(author, account.id));
                    setCleanup(false);
                    return "Cleared.";
                  })
                }
              >
                Clear my outgoing requests
              </Button>
            )}
            <Button
              variant="ghost"
              disabled={busy}
              onClick={() => run(connect)}
            >
              Reconnect Bluesky
            </Button>
          </>
        )}
      </div>
      {["Connections", "Other requests"].map((group) => {
        const list = visible.filter((r) =>
          group === "Connections"
            ? r.relationship === "Mutual follow" ||
              r.relationship === "Following"
            : !(
                r.relationship === "Mutual follow" ||
                r.relationship === "Following"
              ),
        );
        if (!list.length) return null;
        return (
          <div className="ask-flow" key={group}>
            <strong>{group}</strong>
            {list.map((row) => (
              <article className="ask-card" key={row.id}>
                <strong>
                  {row.handle
                    ? "@" + row.handle
                    : "MDT membership key " + short(row.author)}
                </strong>
                <small>
                  {row.relationship ||
                    (row.handle
                      ? "Verified Bluesky account"
                      : "Check the key with your friend")}{" "}
                  · Expires {expiry(row)}
                </small>
                <details>
                  <summary>Public key</summary>
                  <code>{row.author}</code>
                </details>
                {row.intro && <p>{row.intro}</p>}
                {confirm === row.id && (
                  <small>
                    {" "}
                    {pending.includes(row.author)
                      ? "Reuses the existing invitation."
                      : "Uses an invitation slot."}{" "}
                    {row.to
                      ? "Publishes a key-specific invitation and its supporting membership proof to your Bluesky repository."
                      : "You’ll receive signed Markdown to send back privately."}
                  </small>
                )}
                <Button
                  disabled={
                    busy ||
                    (!available &&
                      !pending.includes(row.author) &&
                      confirm !== row.id)
                  }
                  variant="primary"
                  onClick={() => {
                    if (confirm !== row.id) {
                      setConfirm(row.id);
                      return;
                    }
                    void run(async () => {
                      const result = await request<{ grant?: string }>(
                        "review",
                        { link: row.link, approve: true },
                      );
                      setAnswer(result.grant || "");
                      hide(row.id);
                      setConfirm("");
                      change();
                      return result.grant
                        ? "Send the complete invitation to your friend."
                        : "Approved. They can now check their requests.";
                    });
                  }}
                >
                  {confirm === row.id
                    ? "Confirm invitation"
                    : pending.includes(row.author)
                      ? "Resend invitation"
                      : available
                        ? "Invite"
                        : "No invites available"}
                </Button>
                <Button
                  disabled={busy}
                  variant="ghost"
                  onClick={() => hide(row.id)}
                >
                  Dismiss
                </Button>
              </article>
            ))}
          </div>
        );
      })}
      {answer && (
        <>
          <textarea
            aria-label="Signed reply"
            readOnly
            value={answer}
            rows={3}
            onFocus={(e) => e.target.select()}
          />
          <Button onClick={() => run(() => copy(answer))}>
            Copy invitation
          </Button>
        </>
      )}
      {status}
    </div>
  );
  return embedded ? (
    <>
      <h3>{title}</h3>
      {inbox}
    </>
  ) : (
    <details>
      <summary>{title}</summary>
      {inbox}
    </details>
  );
}
