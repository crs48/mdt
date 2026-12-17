import { useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  ArrowDownLeft,
  ArrowUpRight,
  Check,
  CircleAlert,
  Copy,
  FileText,
  RefreshCw,
  Ticket,
  UserPlus,
} from "lucide-react";
import {
  Button,
  Field,
  FieldDescription,
  FieldLabel,
  Textarea,
} from "./components/ui";
import { followAuthor } from "./publicProfile";
import "./peer-connection.css";

type SyncResult = {
  author: string;
  peer: { name: string };
  received: number;
  media_received: number;
  media_pending: number;
  caught_up: boolean;
};

function describe(result: SyncResult) {
  const count = (n: number, noun: string) =>
    `${n} ${noun}${n === 1 ? "" : "s"}`;
  const { received, media_received, media_pending, caught_up } = result;
  const summary = `Received ${count(received, "post")} and ${count(media_received, "file")}.`;
  const pending = media_pending
    ? ` ${count(media_pending, "file")} still pending.`
    : "";
  if (!caught_up) return summary + pending + " Sync again for older posts.";
  if (media_pending)
    return summary + pending + " Sync again when a copy is available.";
  return received || media_received
    ? summary
    : "Posts and media are up to date.";
}

type Action = "sync" | "ticket" | "copy" | "follow";
type Feedback = { action: Action; text: string; error?: boolean };

export function PeerConnection({
  ticket,
  setTicket,
  peer,
  setPeer,
  contacts,
  posts,
  paused,
  onSynced,
}: {
  ticket: string;
  setTicket: (value: string) => void;
  peer: string;
  setPeer: (value: string) => void;
  contacts: { author: string }[];
  posts: (author: string) => void;
  paused?: string;
  onSynced: () => Promise<void>;
}) {
  const pending = useRef(false);
  const [busy, setBusy] = useState<Action>();
  const [feedback, setFeedback] = useState<Feedback>();
  const [synced, setSynced] = useState<SyncResult>();
  const following = contacts.some((c) => c.author === synced?.author);
  const output = useRef<HTMLTextAreaElement>(null);

  async function run(action: Action) {
    if (pending.current || (action === "sync" && !peer.trim())) return;
    pending.current = true;
    setBusy(action);
    setFeedback(undefined);
    try {
      if (action === "sync") {
        setSynced(undefined);
        const result = await invoke<SyncResult>("sync_peer", {
          ticket: peer.trim(),
        });
        setSynced(result);
        const text = describe(result);
        try {
          await onSynced();
          setFeedback({ action, text });
        } catch {
          setFeedback({
            action,
            error: true,
            text: text + " Refresh Home to see the changes.",
          });
        }
      } else if (action === "follow") {
        if (!synced || following) return;
        await followAuthor(synced.author, synced.peer.name, true);
        await onSynced();
      } else if (action === "ticket") {
        setTicket(await invoke<string>("peer_ticket"));
        setFeedback({
          action,
          text: ticket ? "Ticket refreshed." : "Ticket ready to copy.",
        });
      } else {
        await navigator.clipboard.writeText(ticket);
        setFeedback({ action, text: "Peer ticket copied." });
      }
    } catch (error) {
      if (action === "copy") {
        output.current?.focus();
        output.current?.select();
      }
      setFeedback({
        action,
        error: true,
        text:
          action === "follow"
            ? `Couldn’t update Following. ${String(error)}`
            : action === "copy"
              ? "Clipboard unavailable. Copy the selected ticket manually."
              : action === "sync"
                ? `Couldn’t sync. ${String(error)}. Check the ticket and try again.`
                : `Couldn’t get your ticket. ${String(error)}. Try again.`,
      });
    } finally {
      setBusy(undefined);
      pending.current = false;
    }
  }

  const status = feedback && (
    <p className="peer-feedback" role={feedback.error ? "alert" : "status"}>
      {feedback.error ? <CircleAlert /> : <Check />}
      {feedback.text}
    </p>
  );

  return (
    <div className="peer-connection">
      <section>
        <Field>
          <FieldLabel>
            <ArrowDownLeft /> A friend’s peer ticket
          </FieldLabel>
          <FieldDescription>
            Paste their ticket to download their public posts and media
            directly, without a tracker.
          </FieldDescription>
          <Textarea
            id="peer"
            className="ticket-input"
            placeholder="mdt1:…"
            spellCheck={false}
            autoCapitalize="none"
            autoCorrect="off"
            value={peer}
            readOnly={busy === "sync" || busy === "follow"}
            onValueChange={(value) => {
              setPeer(value);
              setSynced(undefined);
              if (feedback?.action === "sync" || feedback?.action === "follow")
                setFeedback(undefined);
            }}
            submitShortcut="mod+enter"
            onSubmit={() => run("sync")}
          />
        </Field>
        <div className="peer-actions">
          {busy === "sync" && <span role="status">Syncing…</span>}
          <Button
            variant="primary"
            disabled={!!busy || !peer.trim()}
            onClick={() => run("sync")}
          >
            <RefreshCw /> Sync with peer
          </Button>
        </div>
        {(feedback?.action === "sync" || feedback?.action === "follow") &&
          status}
        {synced && (
          <div className="peer-actions peer-result">
            <span>
              <bdi>{synced.peer.name}</bdi>
              <small>
                {synced.author.slice(0, 8)}…{synced.author.slice(-6)}
              </small>
            </span>
            {following ? (
              <span>
                <Check /> Following
              </span>
            ) : (
              <Button
                variant="secondary"
                disabled={!!busy}
                onClick={() => run("follow")}
              >
                <UserPlus /> Follow
              </Button>
            )}
            <Button
              variant="primary"
              disabled={!!busy}
              onClick={() => posts(synced.author)}
            >
              <FileText /> View posts
            </Button>
          </div>
        )}
      </section>

      <section>
        <h3>
          <ArrowUpRight /> Your peer ticket
        </h3>
        <p>
          Only send this ticket to people you trust. It includes your connection
          details. Anyone with it can request public posts and files on this
          device while sharing is on.
        </p>
        {paused && (
          <p className="peer-feedback" role="status">
            {paused}
          </p>
        )}
        {ticket && !paused && (
          <Textarea
            ref={output}
            className="ticket-output"
            aria-label="Your peer ticket"
            value={ticket}
            readOnly
            spellCheck={false}
            onFocus={(event) => event.currentTarget.select()}
          />
        )}
        {!paused && (
          <div className="peer-actions">
            {busy === "ticket" && <span role="status">Getting ticket…</span>}
            <Button
              variant={ticket ? "ghost" : "secondary"}
              disabled={!!busy}
              onClick={() => run("ticket")}
            >
              {ticket ? <RefreshCw /> : <Ticket />}
              {ticket ? "Refresh ticket" : "Start peer sharing"}
            </Button>
            {ticket && (
              <Button
                variant="secondary"
                disabled={!!busy}
                onClick={() => run("copy")}
              >
                <Copy /> Copy ticket
              </Button>
            )}
          </div>
        )}
        {!paused &&
          (feedback?.action === "ticket" || feedback?.action === "copy") &&
          status}
      </section>
    </div>
  );
}
