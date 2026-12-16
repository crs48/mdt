import * as Y from "yjs";
import { blocksToYDoc, yDocToBlocks } from "@blocknote/core/yjs";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { makeEditor, importText, exportText } from "./BlockEditor";
import type { Credits } from "./display";

const bytes = (n: number) => crypto.getRandomValues(new Uint8Array(n));
const hex = (v: Uint8Array) =>
  Array.from(v, (x) => x.toString(16).padStart(2, "0")).join("");
function base64(v: Uint8Array) {
  let s = "";
  for (let i = 0; i < v.length; i += 8192)
    s += String.fromCharCode(...v.subarray(i, i + 8192));
  return btoa(s);
}
const unpack = (s: string) => Uint8Array.from(atob(s), (c) => c.charCodeAt(0));
type ResponseData = {
  events: string[];
  frozen: boolean;
  post?: string;
  base?: string;
  after: number;
};
type Change = { id: string; name: string; updates: string[] };
type DraftState = {
  status: string;
  credits: Credits;
  text: string;
  locked: boolean;
  post?: string;
};
const remote = Symbol("relay");

// Replay in relay order on a separate document, so attribution does not depend
// on which edits a client happened to see optimistically.
export function changedLines(
  before: string,
  after: string,
  prior: number[][],
  author: number,
) {
  const a = before ? before.split("\n") : [],
    b = after ? after.split("\n") : [];
  let left = 0,
    right = 0;
  while (left < a.length && left < b.length && a[left] === b[left]) left++;
  while (
    right < a.length - left &&
    right < b.length - left &&
    a[a.length - right - 1] === b[b.length - right - 1]
  )
    right++;
  const old = prior.slice(left, a.length - right);
  const next = b.slice(left, b.length - right);
  const changed = next.map((line, i) => {
    if (!line.trim()) return [];
    const previous =
      next.length === 1
        ? old.flat()
        : old.length === 1
          ? old[0]
          : (old[i] ?? []);
    return [...new Set([...previous, author])];
  });
  return [
    ...prior.slice(0, left),
    ...changed,
    ...prior.slice(a.length - right),
  ];
}
export class LiveRoom {
  private key!: CryptoKey;
  private room = "";
  private owner = "";
  private pending: string[] = [];
  private sent = "";
  private cursor = 0;
  private serial = Promise.resolve();
  private timer?: ReturnType<typeof setTimeout>;
  private writer = makeEditor();
  private log = new Y.Doc();
  private doc = new Y.Doc();
  private ids: string[] = [];
  private id = hex(bytes(12));
  private listeners = new Set<() => void>();
  private state: DraftState = {
    text: "",
    status: "Connecting…",
    credits: { authors: [], lines: [] },
    locked: false,
  };
  private stopped = false;
  private late = false;
  private constructor(private name: string) {}
  link = "";
  readonly expires = Date.now() + 4 * 3600 * 1000;
  get session() {
    return this.binding;
  }
  private binding!: {
    fragment: Y.XmlFragment;
    user: { name: string; color: string };
  };
  snapshot = () => this.state;
  subscribe = (fn: () => void) => {
    this.listeners.add(fn);
    return () => {
      this.listeners.delete(fn);
    };
  };
  private update(patch: Partial<DraftState>) {
    this.state = { ...this.state, ...patch };
    this.listeners.forEach((fn) => fn());
  }
  static async open(name: string, text: string, secret?: string) {
    const host = !secret;
    const token = secret ?? hex(bytes(32));
    if (!/^[0-9a-f]{64}$/.test(token)) throw Error("Invalid invitation");
    const data = Uint8Array.from(token.match(/../g)!, (v) => parseInt(v, 16));
    const live = new LiveRoom(name.trim().slice(0, 60) || "Guest");
    live.room = hex(
      new Uint8Array(await crypto.subtle.digest("SHA-256", data)),
    );
    live.key = await crypto.subtle.importKey("raw", data, "AES-GCM", false, [
      "encrypt",
      "decrypt",
    ]);
    if (host) {
      live.owner = hex(bytes(32));
      live.doc = blocksToYDoc(live.writer, importText(live.writer, text));
      live.pending.push(base64(Y.encodeStateAsUpdate(live.doc)));
    }
    live.binding = {
      fragment: live.doc.getXmlFragment("prosemirror"),
      user: { name: live.name, color: host ? "#9f96ff" : "#59cab3" },
    };
    const reply = await live.exchange(host ? "create" : "sync");
    if (host && (!reply.base || !reply.base.startsWith("https://")))
      throw Error("The configured tracker cannot host live drafts.");
    if (host) live.link = reply.base + "/#compose=" + token;
    live.doc.on("update", (update: Uint8Array, origin: unknown) => {
      if (origin !== remote && !live.state.locked) {
        live.pending.push(base64(update));
        live.update({ status: "Syncing…" });
      }
    });
    live.schedule();
    return live;
  }
  private schedule() {
    if (this.stopped || this.state.post) return;
    this.timer = setTimeout(() => {
      this.run("sync")
        .catch((e) => this.update({ status: "Sync paused · " + String(e) }))
        .finally(() => this.schedule());
    }, 500);
  }
  private async seal(change: Change) {
    const iv = bytes(12);
    const ciphertext = await crypto.subtle.encrypt(
      { name: "AES-GCM", iv },
      this.key,
      new TextEncoder().encode(JSON.stringify(change)),
    );
    const result = new Uint8Array(12 + ciphertext.byteLength);
    result.set(iv);
    result.set(new Uint8Array(ciphertext), 12);
    return base64(result);
  }
  private async apply(event: string) {
    const packed = unpack(event);
    const raw = await crypto.subtle.decrypt(
      { name: "AES-GCM", iv: packed.slice(0, 12) },
      this.key,
      packed.slice(12),
    );
    const change: Change = JSON.parse(new TextDecoder().decode(raw));
    if (
      !/^[a-f0-9]{24}$/.test(change.id) ||
      typeof change.name !== "string" ||
      !Array.isArray(change.updates)
    )
      throw Error("Invalid edit");
    let {
      text,
      credits: { authors, lines },
    } = this.state;
    for (const value of change.updates) {
      const update = unpack(value);
      Y.applyUpdate(this.log, update);
      Y.applyUpdate(this.doc, update, remote);
      const blocks = yDocToBlocks(this.writer, this.log);
      const next = exportText(this.writer, blocks);
      if (next === text) continue;
      let index = this.ids.indexOf(change.id);
      if (index < 0) {
        index = this.ids.push(change.id) - 1;
        const name = change.name.trim().slice(0, 60) || "Guest";
        authors = [
          ...authors,
          authors.includes(name) ? name + " · " + change.id.slice(0, 5) : name,
        ];
      }
      lines = changedLines(text, next, lines, index);
      text = next;
    }
    this.cursor++;
    this.update({ text, credits: { authors, lines } });
  }
  private async exchange(action: string, post = "") {
    if (
      !this.sent &&
      this.pending.length &&
      (action === "create" || action === "sync")
    ) {
      const changes = this.pending.splice(0);
      this.sent = await this.seal({
        id: this.id,
        name: this.name,
        updates: changes,
      });
    }
    const request = {
      room: this.room,
      action,
      owner: this.owner,
      after: this.cursor,
      event: this.sent,
      post,
    };
    let reply: ResponseData;
    if (isTauri())
      reply = await invoke<ResponseData>("draft_exchange", { request });
    else {
      const res = await fetch("/v1/drafts", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(request),
        signal: AbortSignal.timeout(10000),
      });
      if (!res.ok)
        throw Error(
          res.status === 404 ? "Invite expired or closed" : "Relay unavailable",
        );
      reply = await res.json();
    }
    if (action === "close") return reply;
    if (reply.after !== this.cursor || !Array.isArray(reply.events))
      throw Error("Incompatible tracker");
    const late =
      reply.frozen &&
      !!(
        this.pending.length ||
        (this.sent && !reply.events.includes(this.sent))
      );
    for (const event of reply.events) await this.apply(event);
    this.sent = "";
    this.late ||= late;
    this.update({
      locked: reply.frozen,
      post: reply.post,
      status: this.late
        ? "Locked · local edits arrived too late"
        : reply.post
          ? "Published"
          : reply.frozen
            ? "Locked for publication"
            : this.pending.length
              ? "Syncing…"
              : "Live",
    });
    return reply;
  }
  private run(action: string, post = "") {
    const op = this.serial.then(() => this.exchange(action, post));
    this.serial = op.then(
      () => {},
      () => {},
    );
    return op;
  }
  async freeze(expected: string) {
    if (!this.state.locked) {
      await this.run("sync");
      if (this.state.text !== expected || this.pending.length)
        throw Error("The draft changed. Review it and publish again.");
      await this.run("freeze");
    }
    if (
      !this.state.locked ||
      this.state.text !== expected ||
      this.pending.length
    )
      throw Error("A collaborator edited the draft. Review and retry.");
    return this.state.credits;
  }
  stop() {
    this.stopped = true;
    clearTimeout(this.timer);
  }
  async close() {
    await this.run("close");
    this.stop();
  }
  async published(id: string) {
    this.stop();
    await this.run("publish", id);
  }
}
