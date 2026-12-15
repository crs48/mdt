import { invoke } from "@tauri-apps/api/core";
import type { Post } from "./types";

export type Group = "expressed" | "engaged";
export type Topic = {
  key: string;
  label: string;
  original: string;
  hidden: boolean;
  score: number;
  recent: number;
  previous: number;
  evidence: { id: string; kind: string; at: number }[];
};
export type PrivateInterests = {
  declared: string[];
  expressed: Topic[];
  engaged: Topic[];
  tracking: boolean;
  read_count: number;
};
export type InterestAction =
  | {
      type: "edit";
      group: Group;
      key: string;
      label: string | null;
      hidden: boolean;
    }
  | { type: "track_reads"; enabled: boolean }
  | { type: "clear_reads" }
  | { type: "rebuild" };

export type InterestComparison = {
  related: { mine: string; theirs: string }[];
  recommendations: { post: Post; interests: string[] }[];
};

export const topicKey = (topic: string) =>
  topic.trim().normalize("NFC").toLowerCase();

export function privateInterests(
  bookmarks: string[],
  action: InterestAction | null = null,
) {
  return invoke<PrivateInterests>("private_interests", { bookmarks, action });
}

export function interestComparison(author: string, bookmarks: string[]) {
  return invoke<InterestComparison>("interest_comparison", {
    author,
    bookmarks,
  });
}

export function interestPost(id: string) {
  return invoke<Post>("interest_post", { id });
}
