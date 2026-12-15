import { RequestInbox, RequestInvitation } from "./InviteRequests";
import { useState, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Button, Tabs, TabsList, TabsPanel, TabsTab } from "./components/ui";
import {
  BadgeCheck,
  Inbox,
  KeyRound,
  Ticket,
  UserRoundPlus,
  UsersRound,
} from "lucide-react";
import "./community.css";
import {
  SendBluesky,
  ReceiveBluesky,
  type Reservation,
} from "./BlueskyInvites";

export type Community = {
  author: string;
  root: string;
  pinned: string | null;
  members: string[];
  available: number;
  pending: string[];
  bluesky: Reservation[];
  endorsements: string[];
  contributors: number;
  conflicts: number;
};

const request = <T,>(method: string, args = {}) =>
  invoke<T>("network_request", { request: { method, ...args } });
const short = (key: string) => key.slice(0, 8) + "…" + key.slice(-6);
const validKey = (value: unknown): value is string =>
  typeof value === "string" && /^[a-f0-9]{64}$/.test(value);

function preview(input: string) {
  const payload = input
    .replaceAll("\r\n", "\n")
    .split("\n```mdt-proof\nMDT2:")[1];
  if (!payload?.endsWith("\n```")) return;
  try {
    const { proof, offer } = JSON.parse(payload.slice(0, -4));
    if (validKey(proof.root) && validKey(offer.from) && validKey(offer.to))
      return { root: proof.root, inviter: offer.from, recipient: offer.to };
  } catch {
    return;
  }
}

type Section = "invite" | "requests" | "community";

function Slots({ community: c }: { community: Community }) {
  const remaining = 3 - (c.contributors % 3);
  return (
    <details className="invite-slots">
      <summary>
        <Ticket aria-hidden />
        <strong>
          {c.available} {c.available === 1 ? "invitation" : "invitations"}{" "}
          available
        </strong>
        <span>
          {c.contributors >= 9
            ? "All five unlocked"
            : `Next at ${c.contributors + remaining} thanks · ${c.contributors} so far`}
        </span>
      </summary>
      <p>
        You start with two invitations. Each time three different members like
        your replies or receive data from you, you earn another invitation, up
        to five in total. Each member counts once.
      </p>
    </details>
  );
}

export function CommunityPanel({
  community: c,
  networkView = false,
  initialSection = "invite",
}: {
  community: Community;
  networkView?: boolean;
  initialSection?: Section;
}) {
  const [asking, setAsking] = useState(initialSection === "requests");
  const offline = useRef<HTMLDetailsElement>(null);
  const [recipient, setRecipient] = useState("");
  const [code, setCode] = useState("");
  const [incoming, setIncoming] = useState("");
  const [message, setMessage] = useState("");
  const [busy, setBusy] = useState(false);
  const member = c.members.includes(c.author);
  const offer = preview(incoming.trim());
  const root = c.root || c.pinned || offer?.root;
  const problem = !offer
    ? "Paste the complete Markdown invitation."
    : offer.recipient !== c.author
      ? "This invitation is for another MDT membership key."
      : offer.root !== root
        ? "This invitation belongs to another community."
        : "";
  async function run(task: () => Promise<string>) {
    setBusy(true);
    setMessage("");
    try {
      setMessage(await task());
      window.dispatchEvent(new Event("mdt-community"));
    } catch (error) {
      setMessage(String(error));
    } finally {
      setBusy(false);
    }
  }
  function copy(text: string) {
    void run(async () => {
      await navigator.clipboard.writeText(text);
      return "Copied.";
    });
  }
  function invite(key: string) {
    void run(async () => {
      const result = await request<{ invitation: string }>("community_invite", {
        recipient: key,
      });
      setCode(result.invitation);
      setRecipient("");
      return (
        "Send this invitation to " + short(key) + ". Only they can accept it."
      );
    });
  }
  const enrollment = (
    <>
      <details ref={offline}>
        <summary>
          {member ? "Accept another endorsement" : "Use an offline invitation"}
        </summary>
        <p className="small muted">
          Send this public MDT membership key to your friend. They can invite
          you even while the tracker is offline.
        </p>
        <code>{c.author}</code>
        <Button onClick={() => copy(c.author)}>Copy my membership key</Button>
        <label>
          Signed invitation
          <textarea
            rows={3}
            value={incoming}
            maxLength={655360}
            spellCheck={false}
            placeholder="# MDT invitation v2…"
            onChange={(e) => setIncoming(e.target.value)}
          />
        </label>
        {incoming && problem && <p role="alert">{problem}</p>}
        {offer && !problem && (
          <>
            <p>
              Check both keys with your friend before trusting this invitation.
            </p>
            <small>Inviter</small>
            <code>{offer.inviter}</code>
            <small>Founding key</small>
            <code>{root}</code>
          </>
        )}
        <p className="small muted">
          Members share signed endorsements and thanks for reply likes and
          seeding. Peers can see who thanked whom and why, without post or file
          IDs.
        </p>
        <Button
          variant="primary"
          disabled={busy || !!problem}
          onClick={() =>
            run(async () => {
              await request("community_accept", {
                invitation: incoming.trim(),
                root,
              });
              setIncoming("");
              return "Endorsement accepted.";
            })
          }
        >
          Verify and accept
        </Button>
      </details>
      {!c.root && (!c.pinned || c.pinned === c.author) && (
        <details>
          <summary>Start an independent community</summary>
          <p>
            This makes your key the founding key for this profile. You won’t be
            able to join another community with this profile. Members share
            endorsements and signed thanks with peers.
          </p>
          <Button
            disabled={busy}
            onClick={() =>
              run(async () => {
                await request("community_found");
                return "Community started.";
              })
            }
          >
            Use my founding key
          </Button>
        </details>
      )}
    </>
  );
  const inbox = (
    <RequestInbox
      author={c.author}
      available={c.available}
      pending={c.pending}
      embedded={networkView}
    />
  );
  const offlineInvite = (
    <details className="invite-offline">
      <summary>
        {networkView && <KeyRound aria-hidden />}Invite offline with an MDT
        membership key
      </summary>
      {!!c.available && (
        <form
          onSubmit={(event) => {
            event.preventDefault();
            invite(recipient.trim());
          }}
        >
          <label>
            Friend’s public MDT membership key
            <input
              value={recipient}
              spellCheck={false}
              placeholder="Paste their 64-character key"
              onChange={(e) => {
                setRecipient(e.target.value);
                setCode("");
              }}
            />
          </label>
          <Button
            type="submit"
            variant="primary"
            disabled={busy || !validKey(recipient.trim())}
          >
            Create invitation
          </Button>
          <small>
            Creating an invitation spends a slot permanently. Check the key
            first.
          </small>
        </form>
      )}
      {c.pending.map((key) => (
        <Button key={key} disabled={busy} onClick={() => invite(key)}>
          Show pending invite for {short(key)}
        </Button>
      ))}
      {code && (
        <>
          <textarea
            aria-label="Your signed invitation"
            readOnly
            rows={3}
            value={code}
            onFocus={(e) => e.target.select()}
          />
          <Button onClick={() => copy(code)}>Copy invitation</Button>
        </>
      )}
    </details>
  );
  const invitationForm = (
    <>
      <SendBluesky items={c.bluesky ?? []} available={c.available} />
      {c.available || c.pending.length || code ? (
        offlineInvite
      ) : (
        <p className="small muted">
          {c.contributors >= 9
            ? "You’ve used all five invitations. Other members can still invite your friends."
            : "You’ve used your current invitations. Sharing files and posting helpful replies can earn you another."}
        </p>
      )}
    </>
  );
  const membership = (
    <>
      <p>Founding key</p>
      <code>{c.root}</code>
      <p>
        {c.contributors} {c.contributors === 1 ? "member has" : "members have"}{" "}
        thanked you.
      </p>
      {c.endorsements.map((key) => (
        <p key={key}>Endorsed by {short(key)}</p>
      ))}
    </>
  );
  return (
    <section
      className={
        networkView ? "community-panel network-invitations" : "community-panel"
      }
      aria-label={networkView ? "Manage invitations" : "Invitations"}
    >
      {c.conflicts > 0 && (
        <p role="alert">
          {c.conflicts} conflicting invitation slots ignored. A separate
          endorsement can restore access.
        </p>
      )}
      {member && networkView ? (
        <Tabs defaultValue={initialSection}>
          <TabsList aria-label="Invitation options">
            <TabsTab value="invite">
              <UserRoundPlus aria-hidden />
              Invite friends
            </TabsTab>
            <TabsTab value="requests">
              <Inbox aria-hidden />
              Requests
            </TabsTab>
            <TabsTab value="community">
              <UsersRound aria-hidden />
              Community
            </TabsTab>
          </TabsList>
          <Slots community={c} />
          <TabsPanel value="invite" keepMounted>
            {invitationForm}
          </TabsPanel>
          <TabsPanel value="requests" keepMounted>
            {inbox}
          </TabsPanel>
          <TabsPanel value="community" keepMounted>
            <div className="invite-membership">
              <h3>
                <BadgeCheck aria-hidden />
                Community details
              </h3>
              <p>
                {c.members.length}{" "}
                {c.members.length === 1 ? "member" : "members"}
              </p>
              {membership}
            </div>
            {enrollment}
          </TabsPanel>
        </Tabs>
      ) : (
        <>
          {member && (
            <>
              <h2>Invite friends</h2>
              <p>
                {c.members.length}{" "}
                {c.members.length === 1 ? "member" : "members"} · {c.available}{" "}
                {c.available === 1 ? "invitation" : "invitations"} available
              </p>
              <p className="small muted">
                Every three different members who like your replies or receive
                data from you unlock another invitation, up to five total. Each
                member counts once.
              </p>
              {inbox}
              {invitationForm}
              <details>
                <summary>Community details</summary>
                {membership}
              </details>
            </>
          )}
          {!member && (
            <>
              {asking ? (
                <RequestInvitation
                  author={c.author}
                  review={(grant) => {
                    setIncoming(grant);
                    setAsking(false);
                    if (offline.current) {
                      offline.current.open = true;
                      requestAnimationFrame(() =>
                        offline.current?.scrollIntoView({ block: "center" }),
                      );
                    }
                  }}
                />
              ) : (
                <ReceiveBluesky author={c.author} />
              )}
              <Button
                variant={asking ? "ghost" : "secondary"}
                onClick={() => setAsking(!asking)}
              >
                {asking ? "I have an invitation" : "Request an invitation"}
              </Button>
            </>
          )}
          {enrollment}
        </>
      )}
      {message && <p role="status">{message}</p>}
    </section>
  );
}
