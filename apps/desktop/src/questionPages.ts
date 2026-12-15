import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";
import type { Post, Prompt } from "./types";

export type Answer = {
  post: Post;
  selection: null | { choice_ids?: string[]; profile: boolean };
};
export type Question = {
  post: Post;
  current: boolean;
  prompt: Prompt;
  fingerprint: string;
  answer_to: string;
  askers: number;
  instances: number;
  answers: Answer[];
  total: number;
  counts: Record<string, number>;
  unresolved: number;
};
export type Section = "asked" | "answered" | "featured";
export const filters = {
  All: "all",
  Same: "same",
  Different: "different",
  Written: "written",
  "Only one": "only_one",
} as const;
export type Filter = keyof typeof filters;
export type Comparison = Record<
  Exclude<(typeof filters)[Filter], "all">,
  number
>;
type Query =
  | { scope: "all" | "unanswered"; search?: string }
  | { scope: Section; person: string }
  | { scope: "compare"; person: string; filter: (typeof filters)[Filter] }
  | { scope: "detail"; id: string };
type Page = {
  items: Question[];
  total: number;
  comparison?: Comparison;
  next: string | null;
};
function distinct<T extends { post: Post }>(a: T[], b: T[]) {
  return [...new Map([...a, ...b].map((x) => [x.post.id, x])).values()];
}
function append(a: Page, b: Page, detail: boolean, me: string): Page {
  if (!detail) return { ...b, items: distinct(a.items, b.items) };
  const q = b.items[0];
  if (!q || !a.items.length) return b;
  // The viewer's current heads accompany every detail page. Replace them as a unit.
  return {
    ...b,
    items: [
      {
        ...q,
        answers: distinct(
          a.items[0].answers.filter((v) => v.post.metadata.author !== me),
          q.answers,
        ),
      },
    ],
  };
}
type Result = {
  key: string;
  version: number;
  data?: Page;
  error?: string;
  fetching: boolean;
  refreshing?: boolean;
};
export function useQuestionPage(
  query: Query | null,
  version: number,
  me: string,
) {
  const [result, set] = useState<Result>();
  // A complete comparison already has every row needed for each filter.
  // Keep larger comparisons on the indexed, cursor-based path.
  const all =
    query?.scope === "compare"
      ? JSON.stringify({ ...query, filter: "all" })
      : undefined;
  const key =
    all &&
    result?.key === all &&
    result.version === version &&
    result.data &&
    !result.data.next
      ? all
      : JSON.stringify(query);
  const sequence = useRef(0);
  const data = result?.key === key ? result.data : undefined;
  const pending =
    !!query &&
    (result?.key !== key || result.version !== version || result.fetching);
  async function load(previous?: Page) {
    if (!query) return;
    const token = ++sequence.current;
    const request = { key, version };
    set({ ...request, data, fetching: true, refreshing: !previous });
    try {
      const next = await invoke<Page>("question_page", {
        query: { ...query, after: previous?.next },
      });
      if (token === sequence.current)
        set({
          ...request,
          fetching: false,
          data: previous
            ? append(previous, next, query.scope === "detail", me)
            : next,
        });
    } catch (error) {
      if (token === sequence.current)
        set({
          ...request,
          data: previous,
          fetching: false,
          error: String(error),
        });
    }
  }
  useEffect(() => {
    if (query) {
      // Resume the same scrolled profile after inspecting one of its answers.
      if (
        data &&
        result?.version === version &&
        !result.fetching &&
        !result.error
      )
        return;
      if ("search" in query && query.search) {
        const timer = setTimeout(() => void load(), 100);
        return () => {
          clearTimeout(timer);
          sequence.current++;
        };
      }
      void load();
    }
    return () => {
      sequence.current++;
    };
  }, [key, version, me]);
  return {
    data,
    pending,
    refreshing: !!data && (result?.version !== version || !!result?.refreshing),
    error: result?.key === key ? result.error : undefined,
    more: () => {
      if (!pending && data?.next) void load(data);
    },
    retry: () => void load(data),
  };
}
export type Pages = ReturnType<typeof useQuestionPage>;
