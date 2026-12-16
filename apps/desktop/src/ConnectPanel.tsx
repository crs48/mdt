import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  ArrowUpRight,
  Check,
  LockKeyhole,
  Radio,
  RefreshCw,
  SquarePen,
  Video,
} from "lucide-react";
import { Button } from "./components/ui";
import { Sheet, Seal } from "./FeedTools";
import { plain } from "./relations";
import type { Post } from "./types";
import {
  openContact,
  type Card,
  type Connections,
  type Contact,
  type Person,
} from "./connect";
import { ConnectSettings } from "./ConnectSettings";
import "./connect-panel.css";

type Props = { connections: Connections };
type Start = (person: Person, kind: "call" | "write") => void;
const label = (card: Card) =>
  ({
    signal: "Signal",
    telegram: "Telegram",
    bluesky: "Bluesky",
    x: "X (Twitter)",
  })[card.service];
function Identity({ person }: { person: Person }) {
  return (
    <div className="connect-identity">
      <Seal id={person.author} />
      <strong>
        <bdi>{person.name}</bdi>
      </strong>
      <code title={person.author}>
        {person.author.slice(0, 8)}…{person.author.slice(-4)}
      </code>
    </div>
  );
}
function useFeedback() {
  const [message, say] = useState("");
  const [failed, setFailed] = useState(false);
  async function run(task: () => Promise<unknown>) {
    say("");
    setFailed(false);
    try {
      const result = await task();
      if (typeof result === "string") say(result);
    } catch (e) {
      setFailed(true);
      say(e instanceof Error ? e.message : String(e));
    }
  }
  return {
    run,
    feedback: message && <p role={failed ? "alert" : "status"}>{message}</p>,
  };
}
function Open({ contact }: { contact: Contact }) {
  const { run, feedback } = useFeedback();
  return (
    <>
      <Button
        variant="secondary"
        onClick={() => run(() => openContact(contact))}
      >
        Open {label(contact.card)} <ArrowUpRight size={14} />
      </Button>
      {feedback}
    </>
  );
}

function Sync({
  connections: c,
  settings = false,
}: Props & { settings?: boolean }) {
  const { run, feedback } = useFeedback();
  const box = c.inbox;
  return (
    <div className="connect-sync">
      <div className="connect-controls">
        <LockKeyhole size={14} aria-hidden />
        <strong>{settings ? "Private inbox" : "Private invitations"}</strong>
        {box && !box.enabled && <span>Sync paused</span>}
        {box && box.pending > 0 && <span>{box.pending} queued</span>}
        <Button
          variant="ghost"
          disabled={c.busy}
          onClick={() => c.sync()}
          data-tip="Sync private invitations and circles"
        >
          <RefreshCw size={13} /> Sync now
        </Button>
      </div>
      {settings && box && (
        <label>
          <input
            type="checkbox"
            checked={box.enabled}
            disabled={c.busy}
            onChange={(e) => {
              const checked = e.target.checked;
              void run(() => c.setSync(checked));
            }}
          />{" "}
          Sync private invitations and circles in the background
        </label>
      )}
      {c.problem && <p role="alert">{c.problem}</p>}
      {feedback}
    </div>
  );
}

export function ConnectProfile({
  connections: c,
  people,
}: Props & { people: [string, string][] }) {
  const { run, feedback } = useFeedback();
  return (
    <div className="connect-profile">
      {c.inbox && (
        <ConnectSettings
          settings={c.inbox.settings}
          save={c.save}
          people={people}
        />
      )}
      <Sync connections={c} settings />
      {!!c.inbox?.contacts.length && (
        <section>
          <h3>Shared with you</h3>
          {c.inbox.contacts.map((contact) => (
            <div className="connect-controls" key={contact.author}>
              <Identity person={contact} />
              <Open contact={contact} />
              <Button
                variant="ghost"
                disabled={c.busy}
                onClick={() => run(() => c.forget(contact.author))}
              >
                Forget
              </Button>
            </div>
          ))}
          {feedback}
        </section>
      )}
    </div>
  );
}

export function ConnectSheet({
  connections: c,
  start,
  people,
  following,
}: Props & { start: Start; people: [string, string][]; following: boolean }) {
  const [share, include] = useState(false);
  const [edit, configure] = useState(false);
  const [sent, markSent] = useState<string[]>([]);
  const send = async (kind: "request" | "card" | "talk") => {
    const result = await c.send(
      kind === "talk" && post
        ? { kind, author, post: post.id, share: !!mine && share }
        : { kind, author },
    );
    markSent((prev) => [...prev, kind]);
    return result;
  };
  const { run, feedback } = useFeedback();
  const box = c.inbox;
  const peer = c.target!;
  const { author, post } = peer;
  const contact = box?.contacts.find((x) => x.author === author);
  const mine = box?.settings.card;
  const title = post ? "Want to talk about this?" : "Connect privately";
  return (
    <Sheet title={title} close={() => c.show(undefined)}>
      <div className="connect-pane">
        <Identity person={peer} />
        {post && <blockquote>{plain(post).slice(0, 240)}</blockquote>}
        {!box ? (
          <Sync connections={c} />
        ) : (
          <>
            {post ? (
              <>
                <p>
                  Send a private invitation to <bdi>{peer.name}</bdi>. It
                  expires in three days.
                  {share &&
                    mine &&
                    " They can keep your link after the invitation expires."}
                </p>
                {mine && (
                  <label>
                    <input
                      type="checkbox"
                      disabled={c.busy || sent.includes("talk")}
                      checked={share}
                      onChange={(e) => include(e.target.checked)}
                    />{" "}
                    Include my {label(mine)} link
                  </label>
                )}
                <div className="connect-controls">
                  <Button
                    variant="primary"
                    disabled={c.busy || sent.includes("talk")}
                    onClick={() => run(() => send("talk"))}
                  >
                    <Radio size={15} /> Send invitation
                  </Button>
                  {contact && <Open contact={contact} />}
                </div>
              </>
            ) : (
              <>
                <div className="connect-controls">
                  {contact ? (
                    <Open contact={contact} />
                  ) : (
                    <Button
                      variant="primary"
                      disabled={c.busy || sent.includes("request")}
                      onClick={() => run(() => send("request"))}
                    >
                      Request contact link
                    </Button>
                  )}
                  {mine && (
                    <Button
                      disabled={c.busy || sent.includes("card")}
                      variant="secondary"
                      onClick={() => run(() => send("card"))}
                    >
                      Share my {label(mine)} link
                    </Button>
                  )}
                </div>
                <p>
                  Requests expire in three days. Each person decides who can
                  reach them. Anyone you share a link with can keep it.
                </p>
                <div className="connect-controls connect-host">
                  <Button variant="ghost" onClick={() => start(peer, "call")}>
                    <Video size={16} /> Invite to a call
                  </Button>
                  <Button variant="ghost" onClick={() => start(peer, "write")}>
                    <SquarePen size={15} /> Write together
                  </Button>
                </div>
              </>
            )}
            {!following && !sent.length && (
              <p>
                You don’t follow this person. If they accept invitations from
                mutuals only, they won’t see yours.
              </p>
            )}
            {feedback}
            {(!box.enabled || !!box.pending || c.problem) && (
              <Sync connections={c} />
            )}
            <Button
              className="connect-edit"
              variant="ghost"
              onClick={() => {
                configure(!edit);
                include(false);
              }}
            >
              {edit
                ? "Hide settings"
                : mine
                  ? "Connection settings"
                  : "Set up my contact link"}
            </Button>
            {edit && (
              <ConnectSettings
                settings={box.settings}
                people={people}
                save={async (settings) => {
                  await c.save(settings);
                  include(false);
                  configure(false);
                }}
              />
            )}
          </>
        )}
      </div>
    </Sheet>
  );
}

const descriptions = {
  request: "would like your contact link.",
  card: "shared a contact link.",
  talk: "would love to talk about this with you.",
  call: "invited you to a private call.",
  write: "invited you to write together.",
};
type ActivityProps = Props & {
  start: Start;
  join: (link: string) => void;
  open: (post: Post) => void;
};
type Invite = NonNullable<Connections["inbox"]>["invitations"][number];
function InvitationRow({
  connections: c,
  item,
  start,
  join,
  open,
}: ActivityProps & { item: Invite }) {
  const { run, feedback } = useFeedback();
  const [post, setPost] = useState<Post>();
  useEffect(() => {
    if (!item.post) return;
    let mounted = true;
    invoke<{ posts: Post[] }>("conversation", {
      ids: [item.post],
      related: false,
    })
      .then(({ posts }) => {
        if (mounted) setPost(posts.find((p) => p.id === item.post));
      })
      .catch(() => {});
    return () => {
      mounted = false;
    };
  }, [item.post]);
  const mine = c.inbox?.settings.card;
  const contact = c.inbox?.contacts.find((p) => p.author === item.author);
  const expiry = new Date(item.expires * 1000);
  const [shared, setShared] = useState(false);
  const [expired, setExpired] = useState(expiry.getTime() <= Date.now());
  useEffect(() => {
    const timer = setTimeout(
      () => setExpired(true),
      Math.max(0, item.expires * 1000 - Date.now()),
    );
    return () => clearTimeout(timer);
  }, [item.expires]);
  if (expired) return null;
  return (
    <article className="connect-invite">
      <Identity person={item} />
      <p>
        <bdi>{item.name}</bdi> {descriptions[item.kind]}
      </p>
      {item.post &&
        (post ? (
          <button className="connect-excerpt" onClick={() => open(post)}>
            {plain(post).slice(0, 210)}
          </button>
        ) : (
          <p>Original post unavailable</p>
        ))}
      <div className="connect-controls">
        {item.link && (
          <Button variant="primary" onClick={() => join(item.link!)}>
            {item.kind === "call" ? "Join call" : "Open shared draft"}
          </Button>
        )}
        {item.kind === "talk" && (
          <Button variant="primary" onClick={() => start(item, "call")}>
            <Video size={15} /> Call now
          </Button>
        )}
        {contact && <Open contact={contact} />}
        {(item.kind === "request" || item.kind === "talk") &&
          (mine ? (
            <Button
              disabled={c.busy || shared}
              variant="secondary"
              onClick={() =>
                run(async () => {
                  const message = await c.send({
                    kind: "card",
                    author: item.author,
                  });
                  setShared(true);
                  return message;
                })
              }
            >
              {shared ? (
                <>
                  <Check size={14} />{" "}
                  {c.inbox?.pending ? "Link queued" : "Link shared"}
                </>
              ) : (
                "Share my " + label(mine) + " link"
              )}
            </Button>
          ) : (
            <Button
              variant="secondary"
              onClick={() => c.show({ author: item.author, name: item.name })}
            >
              Connect
            </Button>
          ))}
        <Button
          variant="ghost"
          disabled={c.busy}
          onClick={() => run(() => c.dismiss(item.id))}
        >
          Dismiss
        </Button>
      </div>
      {feedback}
      <small>
        Expires{" "}
        {expiry.toLocaleString(undefined, {
          month: "short",
          day: "numeric",
          hour: "numeric",
          minute: "2-digit",
        })}
      </small>
    </article>
  );
}

export function ConnectionActivity(props: ActivityProps) {
  return (
    <section className="connect-activity">
      <Sync connections={props.connections} />
      {props.connections.inbox?.invitations.map((item) => (
        <InvitationRow key={item.id} {...props} item={item} />
      ))}
    </section>
  );
}

// The host still previews the camera or draft and explicitly chooses Send.
// No invitation leaves the device just because a recipient was suggested.
export function SendRoom({
  connections: c,
  people,
  initial,
  kind,
  link,
  expires,
}: Props & {
  people: [string, string][];
  initial?: Person;
  kind: "call" | "write";
  link: string;
  expires: number;
}) {
  const [author, choose] = useState(initial?.author || "");
  const [sent, remember] = useState("");
  const { run, feedback } = useFeedback();
  const list = new Map(people);
  for (const person of c.inbox?.contacts ?? [])
    list.set(person.author, person.name);
  if (initial) list.set(initial.author, initial.name);
  if (!list.size) return null;
  return (
    <div className="connect-room">
      <select
        aria-label="Invite an MDT contact"
        value={author}
        disabled={c.busy || (kind === "call" && !!sent)}
        onChange={(e) => choose(e.target.value)}
      >
        <option value="">Invite someone on MDT…</option>
        {Array.from(list, ([key, name]) => (
          <option key={key} value={key}>
            {name} · {key.slice(0, 8)}
          </option>
        ))}
      </select>
      {author && (
        <button
          type="button"
          disabled={c.busy || sent === author}
          onClick={() =>
            run(async () => {
              const result = await c.send({
                kind,
                author,
                link,
                expires: Math.floor(expires / 1000),
              });
              remember(author);
              return result;
            })
          }
        >
          {sent === author ? "Invited" : "Send invite"}
        </button>
      )}
      {feedback}
      {sent && !!c.inbox?.pending && (
        <button
          type="button"
          disabled={c.busy}
          onClick={() =>
            run(async () => {
              const result = await c.sync();
              if (result && !result.pending) return "Sent to the relay.";
              throw Error("Couldn’t sync. Check your network and try again.");
            })
          }
        >
          Sync now
        </button>
      )}
    </div>
  );
}

export function ShareViaContact({
  connections: c,
  post,
}: Props & { post: Post }) {
  const [id, select] = useState("");
  const { run, feedback } = useFeedback();
  const contacts = c.inbox?.contacts;
  if (!contacts?.length) return null;
  const selected = contacts.find((x) => x.author === id);
  return (
    <div className="connect-share">
      <label>
        Share privately
        <select value={id} onChange={(e) => select(e.target.value)}>
          <option value="">Choose a saved contact…</option>
          {contacts.map((x) => (
            <option key={x.author} value={x.author}>
              {x.name} · {label(x.card)} · {x.author.slice(0, 8)}
            </option>
          ))}
        </select>
      </label>
      {selected && (
        <Button
          variant="secondary"
          onClick={() =>
            run(async () => {
              const { config } = await invoke<{ config: { url: string } }>(
                "network_request",
                { request: { method: "network_status" } },
              );
              const url = new URL(config.url);
              if (url.protocol !== "https:")
                throw Error("Choose an HTTPS tracker to share a web link.");
              await navigator.clipboard.writeText(url.origin + "/p/" + post.id);
              await openContact(selected);
              return "Post link copied. Paste it in the conversation.";
            })
          }
        >
          Copy post link and open {label(selected.card)}{" "}
          <ArrowUpRight size={14} />
        </Button>
      )}
      {feedback}
    </div>
  );
}
