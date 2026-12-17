import type { Attribution } from "./vibe-client";
export type Attachment = {
  hash: string;
  name: string;
  mime: string;
  size: number;
};
export type FeedbackMetadata = {
  version: string;
  area: string;
  stack_trace?: string;
};
export type QuestionMode = "single" | "multiple" | "text";
export type Prompt = {
  v: 1;
  prompt: string;
  mode: QuestionMode;
  scope: "shared" | "independent";
  reuse_of?: string;
  options: { id: string; label: string }[];
};
export type Interaction =
  | ({ kind: "question" } & Prompt)
  | { kind: "answer"; v: 1; profile: boolean; choice_ids?: string[] }
  | {
      kind: "poll_report";
      v: 1;
      scope: "public_local";
      question_ids: string[];
      counts: Record<string, number>;
      respondents: number;
      unresolved: number;
    };
export type Post = {
  id: string;
  signature: string;
  header: string;
  body: string;
  metadata: {
    ai?: Attribution[];
    feedback?: FeedbackMetadata;
    format: string;
    interaction?: Interaction;
    author: string;
    name: string;
    created_at: number;
    nonce: string;
    reply_to: string | null;
    attachments: Attachment[];
    revision?: { root: string; parents: string[] };
    withdrawal?: { root: string; scope: "post" };
    source: {
      platform: string;
      account: string;
      post_id: string;
      url: string;
      created_at: string;
    } | null;
  };
};
export type Cursor = { created_at: number; id: string };
export type Circle = {
  id: string;
  label: string;
  owner: string;
  handle: string;
  admin: boolean;
  pending: boolean;
  members: { author: string; name: string }[];
};
export type Snapshot = {
  discover_pilot?: boolean;
  mail_address: string;
  morning?: import("./Morning").Edition | null;
  circles: Circle[];
  circle_identity: { handle: string; verified: boolean } | null;
  mobile: boolean;
  name: string;
  author: string;
  draft: string;
  feed: { posts: Post[]; next: Cursor | null };
  contacts: { author: string; name: string }[];
  deliveries: {
    post_id: string;
    destination: string;
    status: string;
    detail: string | null;
  }[];
  media: Record<string, string>;
};
