import { invoke } from "@tauri-apps/api/core";
import type { Cursor, Post } from "../types";
import type { Labels } from "./rank";

export const sources = {
  local: "Public on device",
  network: "MDT tracker",
  community: "Community Archive",
  archive: "My X posts",
  likes: "My X likes",
};
export type Source = keyof typeof sources;
export type Provider = {
  provider: "local" | "claude" | "codex";
  model: string;
  endpoint: string;
};
export type Rules = { more: string[]; less: string[] };
export type Preferences = Rules & {
  learn: boolean;
  saves: Record<string, number>;
};
export const defaults: Preferences = {
  more: [],
  less: [],
  learn: false,
  saves: {},
};
export type Page = {
  posts: Post[];
  next: Cursor | string | null;
  cache?: "hit" | "stored" | "unavailable";
  fetched_at?: number;
};
export const empty: Page = { posts: [], next: null };
export function loadPage(
  source: Source,
  text: string,
  cursor: Page["next"],
  origin: string,
  refresh = false,
) {
  if (source === "community")
    return invoke<Page>("community_archive_page", {
      query: text,
      cursor,
      ...(refresh ? { refresh: true } : {}),
    });
  if (source === "network")
    return invoke<Page>("discover_network", { origin, text, cursor });
  if (source === "likes")
    return invoke<Page>("discover_likes", { text, cursor });
  return invoke<Page>("discover_local", {
    text,
    cursor,
    archive: source === "archive",
  });
}

export function preferences(value: unknown): Preferences {
  const valid = (terms: unknown): terms is string[] =>
    Array.isArray(terms) &&
    terms.length <= 100 &&
    terms.every((t) => typeof t === "string" && t.length <= 128);
  if (value == null) return defaults;
  const v = value as Preferences;
  if (
    !valid(v.more) ||
    !valid(v.less) ||
    typeof v.learn !== "boolean" ||
    !v.saves ||
    typeof v.saves !== "object" ||
    Array.isArray(v.saves) ||
    !Object.values(v.saves).every(Number.isFinite)
  )
    throw Error(
      "Discover settings could not be read. Reset them to start over.",
    );
  return v;
}

export function applyTerms(base: Preferences, edit: Rules): Preferences {
  const clean = (terms: string[]) =>
    Array.from(
      new Set(terms.map((t) => t.trim().toLowerCase()).filter(Boolean)),
    );
  const more = clean(edit.more),
    less = clean(edit.less);
  const trim = (next: string[], current: string[], other: string[]) =>
    clean([...next, ...current])
      .filter((t) => !other.includes(t))
      .slice(0, 100);
  return {
    ...base,
    more: trim(more, base.more, less),
    less: trim(less, base.less, more),
  };
}

// Serialize writes across unmounts so a late write cannot restore a reset profile.
let writing = Promise.resolve();
export function persist(command: string, args?: Record<string, unknown>) {
  const job = writing.then(() => invoke<void>(command, args));
  writing = job.catch(() => {});
  return job;
}
export async function loadPreferences() {
  await writing;
  return preferences(await invoke("discover_settings"));
}

export async function labelKey(provider: Provider) {
  const encoded = new TextEncoder().encode(
    JSON.stringify([provider.endpoint, provider.model]),
  );
  const digest = await crypto.subtle.digest("SHA-256", encoded);
  const version =
    "intent-1:" +
    Array.from(new Uint8Array(digest), (n) =>
      n.toString(16).padStart(2, "0"),
    ).join("");
  return { method: provider.provider, version };
}
export function isLoopback(provider: Provider) {
  if (provider.provider !== "local") return false;
  try {
    return ["localhost", "127.0.0.1", "[::1]"].includes(
      new URL(provider.endpoint).hostname,
    );
  } catch {
    return false;
  }
}
export async function cachedLabels(ids: string[], target: Provider) {
  if (!ids.length) return {};
  await writing;
  return invoke<Record<string, Labels>>("discover_annotations", {
    ids,
    ...(await labelKey(target)),
  });
}
