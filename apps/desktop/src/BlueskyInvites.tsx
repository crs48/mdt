import { createContext, useContext, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Button } from "./components/ui";

type Account = { id: string; handle: string };
type Preview = {
  id: string;
  link: string;
  inviter: string;
  recipient: string;
  did: string;
  root: string;
};
export type Reservation = {
  id: string;
  handle: string;
  published: boolean;
  delivered: boolean;
  ticket: { issuer: string; recipient: string };
};
export const InviteAccount = createContext<Account | undefined>(undefined);
const call = <T,>(method: string, args = {}) =>
  invoke<T>("network_request", { request: { method, ...args } });
const refresh = () => window.dispatchEvent(new Event("mdt-community"));
const signIn = (handle = "") =>
  invoke<Account>("connect_social", { platform: "bluesky", handle });
const check = (id: string) =>
  call<{ delivered: boolean }>("bluesky_invite_check", { id });

// Check only explicitly published, outstanding tickets. Keep this running when
// the user leaves Network. No activity when disconnected or all are delivered.
export function useInviteDelivery(
  items: Reservation[] | undefined,
  account?: string,
) {
  const ids = items
    ?.filter((r) => r.published && !r.delivered && r.ticket.issuer === account)
    .map((r) => r.id)
    .join(",");
  useEffect(() => {
    if (!ids) return;
    let stopped = false;
    let timer: ReturnType<typeof setTimeout>;
    async function sweep() {
      for (const id of ids!.split(",")) {
        if (stopped) return;
        try {
          if ((await check(id)).delivered) refresh();
        } catch {
          /* Manual retry in Network surfaces provider errors. */
        }
      }
      if (!stopped) timer = setTimeout(sweep, 60000);
    }
    timer = setTimeout(sweep, 2000);
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  }, [ids]);
}
function useAction() {
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");
  const [error, setError] = useState("");
  async function run(fn: () => Promise<string>) {
    setBusy(true);
    setMessage("");
    setError("");
    try {
      setMessage(await fn());
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
      refresh();
    }
  }
  const status = (
    <>
      {error && <p role="alert">{error}</p>}
      {message && <p role="status">{message}</p>}
      {busy && <p role="status">Working…</p>}
    </>
  );
  return { run, busy, status };
}
export function SendBluesky({
  available,
  items,
}: {
  available: number;
  items: Reservation[];
}) {
  const account = useContext(InviteAccount);
  const [handle, setHandle] = useState("");
  const [target, setTarget] = useState<{ handle: string; did: string }>();
  const { run, busy, status } = useAction();
  return (
    <div className="sky-invite">
      {available > 0 && (
        <form
          className="sky-lookup"
          onSubmit={(e) => {
            e.preventDefault();
            void run(async () => {
              if (!target) {
                setTarget(
                  await call("bluesky_invite", { handle: handle.trim() }),
                );
                return "";
              }
              if (!account) {
                await signIn();
                return "Connected. Confirm your invitation.";
              }
              await call("bluesky_invite", target);
              setTarget(undefined);
              setHandle("");
              return "Invitation ready. Send the link or open a Bluesky draft.";
            });
          }}
        >
          <label>
            Bluesky handle
            <input
              placeholder="@friend.bsky.social"
              autoCapitalize="none"
              autoCorrect="off"
              spellCheck={false}
              value={handle}
              onChange={(e) => {
                setHandle(e.target.value);
                setTarget(undefined);
              }}
            />
          </label>
          {!target && (
            <small>Check the account before you spend an invitation.</small>
          )}
          {target && (
            <>
              <strong>@{target.handle}</strong>
              <small>
                The invite stays with this account even if its handle changes.
              </small>
              <details>
                <summary>Verified account ID</summary>
                <code>{target.did}</code>
              </details>
              {account && (
                <small>
                  Uses one slot. MDT publishes the signed invite and membership
                  proof as public records under @{account.handle}. You choose
                  whether to post to your feed.
                </small>
              )}
            </>
          )}
          <Button
            type="submit"
            variant="primary"
            disabled={busy || !handle.trim()}
          >
            {!target
              ? "Find account"
              : account
                ? "Create invite link"
                : "Connect my Bluesky"}
          </Button>
        </form>
      )}
      {items.map((r) => {
        const link = "https://mdt.sh/invite/#" + r.ticket.issuer + "/" + r.id;
        return (
          <div className="sky-ticket" key={r.id}>
            <strong>@{r.handle}</strong>
            <small>
              {r.delivered
                ? "Membership proof ready"
                : r.published
                  ? "Waiting for acceptance"
                  : "Publication incomplete"}
            </small>
            {r.published && (
              <>
                <Button
                  disabled={busy}
                  onClick={() =>
                    run(async () => {
                      await navigator.clipboard.writeText(link);
                      return "Link copied.";
                    })
                  }
                >
                  Copy link
                </Button>
                <Button
                  disabled={busy}
                  onClick={() =>
                    run(async () => {
                      const current = await call<{ did: string }>(
                        "bluesky_invite",
                        { handle: r.handle },
                      );
                      if (current.did !== r.ticket.recipient)
                        throw Error(
                          "That handle now belongs to someone else. Copy the link and send it to the original account.",
                        );
                      await call("bluesky_invite_compose", { id: r.id });
                      return "Review the draft in Bluesky before posting.";
                    })
                  }
                >
                  Share on Bluesky ↗
                </Button>
                <details>
                  <summary>Show link</summary>
                  <code>{link}</code>
                </details>
              </>
            )}
            {!r.delivered && (
              <Button
                disabled={busy}
                variant="ghost"
                onClick={() =>
                  run(async () =>
                    (await check(r.id)).delivered
                      ? "Delivered."
                      : r.published
                        ? "No claim yet."
                        : "Published.",
                  )
                }
              >
                {r.published ? "Check now" : "Retry publication"}
              </Button>
            )}
          </div>
        );
      })}
      {status}
      {(items.length > 0 || target) && (
        <details>
          <summary>Having trouble connecting?</summary>
          <Button
            disabled={busy}
            onClick={() =>
              run(async () => {
                await signIn(account?.handle);
                return "Connected. Retry the invitation.";
              })
            }
          >
            Reconnect Bluesky
          </Button>
        </details>
      )}
    </div>
  );
}
export function ReceiveBluesky({ author }: { author: string }) {
  const account = useContext(InviteAccount);
  const storage = "mdt:waiting-invite:" + author;
  const [input, setInput] = useState("");
  const [preview, setPreview] = useState<Preview>();
  const [waiting, setWaiting] = useState<Preview | undefined>(() => {
    try {
      return JSON.parse(localStorage.getItem(storage) || "null") || undefined;
    } catch {
      return undefined;
    }
  });
  const { run, busy, status } = useAction();
  const [retry, setRetry] = useState("");
  const latest = useRef(waiting);
  latest.current = waiting;
  useEffect(() => {
    if (!waiting || account?.id !== waiting.did) return;
    let stopped = false;
    let timer: ReturnType<typeof setTimeout>;
    const { id, link } = waiting;
    async function poll() {
      try {
        const { joined } = await call<{ joined: boolean }>(
          "bluesky_invite_accept",
          { link, id, poll: true },
        );
        if (stopped || latest.current?.id !== id) return;
        if (joined) {
          localStorage.removeItem(storage);
          window.dispatchEvent(new Event("mdt-bluesky-joined"));
          refresh();
          return;
        }
        setRetry("");
      } catch (error) {
        if (!stopped) setRetry(String(error));
      }
      if (!stopped) timer = setTimeout(poll, 15000);
    }
    timer = setTimeout(poll, 4000);
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  }, [waiting, account?.id, storage]);
  const current = waiting || preview;
  const matched = current && account?.id === current.did;
  return (
    <div className="sky-invite">
      {!waiting && (
        <label>
          Invite link or Bluesky post
          <input
            value={input}
            disabled={busy}
            onChange={(e) => {
              setInput(e.target.value);
              setPreview(undefined);
            }}
            autoCapitalize="none"
            spellCheck={false}
            placeholder="Paste your link here"
          />
        </label>
      )}
      {current && (
        <>
          <strong>
            @{current.inviter} invited @{current.recipient}
          </strong>
          <details>
            <summary>Founding key</summary>
            <code>{current.root}</code>
          </details>
          {!waiting && (
            <small>
              Accepting publishes your signed claim on Bluesky and shares
              membership and contribution records with peers. No feed post is
              created.
            </small>
          )}
          {waiting && matched && (
            <p role="status">
              {retry
                ? retry + " Retrying…"
                : "Waiting for your friend’s MDT app to confirm. You can close MDT and return later."}
            </p>
          )}
        </>
      )}
      {(!waiting || !matched) && (
        <Button
          variant="primary"
          disabled={busy || (!input.trim() && !waiting)}
          onClick={() =>
            run(async () => {
              if (!current) {
                setPreview(
                  await call("bluesky_invite_accept", { link: input.trim() }),
                );
                return "";
              }
              if (!matched) {
                const result = await signIn(current.recipient);
                if (result.id !== current.did)
                  throw Error("Sign in with the invited account.");
                return "";
              }
              const { joined } = await call<{ joined: boolean }>(
                "bluesky_invite_accept",
                { link: current.link, id: current.id },
              );
              if (joined) {
                window.dispatchEvent(new Event("mdt-bluesky-joined"));
                return "Joined.";
              }
              setWaiting(current);
              localStorage.setItem(storage, JSON.stringify(current));
              return "";
            })
          }
        >
          {!current
            ? "Check invitation"
            : matched
              ? "Accept invitation"
              : "Sign in as @" + current.recipient}
        </Button>
      )}
      {waiting && (
        <Button
          variant="ghost"
          onClick={() => {
            localStorage.removeItem(storage);
            setWaiting(undefined);
            setPreview(undefined);
            setInput("");
          }}
        >
          Stop checking
        </Button>
      )}
      {current && matched && (
        <Button
          variant="ghost"
          disabled={busy}
          onClick={() =>
            run(async () => {
              await signIn(current.recipient);
              return "Reconnected.";
            })
          }
        >
          Reconnect Bluesky
        </Button>
      )}
      {status}
    </div>
  );
}
