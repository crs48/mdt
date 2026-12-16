import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useRef, useState } from "react";
import type { Post } from "./types";

export type Card = { service: string; link: string };
export type Settings = {
  card: Card | null;
  requests: "mutuals" | "anyone" | "nobody";
  automatic: boolean;
  calls: "mutuals" | "selected" | "nobody";
  selected: string[];
};
export type Person = { author: string; name: string };
export type Contact = Person & { card: Card };
type Kind = "talk" | "request" | "card" | "call" | "write";
type Invitation = Person & {
  id: string;
  kind: Kind;
  post: string | null;
  card: Card | null;
  link: string | null;
  expires: number;
};
type Inbox = {
  settings: Settings;
  contacts: Contact[];
  invitations: Invitation[];
  pending: number;
  enabled: boolean;
  problem: string | null;
};
type Action =
  | {
      type: "send";
      author: string;
      kind: Kind;
      post?: string;
      link?: string;
      share?: boolean;
      expires?: number;
    }
  | { type: "settings"; settings: Settings }
  | { type: "dismiss"; id: string }
  | { type: "forget"; author: string };

export type Connections = ReturnType<typeof useConnections>;
export function useConnections(me: string | undefined, active: boolean) {
  const [inbox, setInbox] = useState<Inbox>();
  const [problem, setProblem] = useState("");
  const [busy, setBusy] = useState(false);
  const [target, show] = useState<Person & { post?: Post }>();
  const [seen, mark] = useState<string[]>([]);
  const writing = useRef(false);
  const sequence = useRef(0);
  const load = useCallback(async (action?: Action, sync = false) => {
    const exclusive = !!action || sync;
    if (writing.current) {
      if (exclusive) throw Error("Please wait for the current update.");
      return;
    }
    const id = ++sequence.current;
    if (exclusive) {
      writing.current = true;
      setBusy(true);
    }
    try {
      const result = action
        ? await invoke<Inbox>("connect_action", { action })
        : await invoke<Inbox>("connect_state", { sync });
      if (id !== sequence.current) return;
      setInbox(result);
      if (exclusive || !result.pending) setProblem(result.problem || "");
      return result;
    } catch (e) {
      if (id === sequence.current && !action) setProblem(String(e));
      if (action) throw e;
    } finally {
      if (exclusive) {
        writing.current = false;
        setBusy(false);
      }
    }
  }, []);
  useEffect(
    () => () => {
      sequence.current++;
    },
    [me],
  );
  useEffect(() => {
    if (!me) return;
    // The host owns all network polling. Refresh the local view only.
    function refresh() {
      if (!document.hidden) void load();
    }
    refresh();
    const timer = window.setInterval(refresh, active ? 5000 : 15000);
    document.addEventListener("visibilitychange", refresh);
    return () => {
      clearInterval(timer);
      document.removeEventListener("visibilitychange", refresh);
    };
  }, [me, active, load]);
  useEffect(() => {
    if (active && inbox) mark(inbox.invitations.map((i) => i.id));
  }, [active, inbox]);
  async function send(
    payload: Omit<Extract<Action, { type: "send" }>, "type">,
  ) {
    const next = await load({ type: "send", ...payload });
    if (!next) throw Error("Couldn’t confirm the update. Check Activity.");
    return next.pending
      ? "Queued on this device. Sync in Activity to send."
      : "Sent to the relay. Delivery depends on their settings.";
  }
  const talk = (p: Post) =>
    show({ author: p.metadata.author, name: p.metadata.name, post: p });
  return {
    inbox,
    busy,
    problem,
    target,
    show,
    talk,
    send,
    unread: !!inbox?.invitations.some((i) => !seen.includes(i.id)),
    sync: () => load(undefined, true),
    save: async (settings: Settings) => {
      await load({ type: "settings", settings });
    },
    dismiss: (id: string) => load({ type: "dismiss", id }),
    forget: (author: string) => load({ type: "forget", author }),
    setSync: async (enabled: boolean) => {
      await invoke("save_setting", {
        key: "circle-sync",
        value: enabled ? "on" : "off",
      });
      await load(undefined, enabled);
    },
  };
}

export function openContact({ author, card }: Contact) {
  return invoke<void>("connect_open", { author, expected: card });
}
