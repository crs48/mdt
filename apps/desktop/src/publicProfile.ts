import { invoke } from "@tauri-apps/api/core";
import type { Cursor, Post } from "./types";

export type ProfileTheme = "dusk" | "meadow" | "ember" | "iris";
export type ProfileDraft = {
  bio: string;
  now: string;
  interests: string[];
  url: string;
  theme: ProfileTheme;
  featured: { id: string; caption: string }[];
  // Explicit snapshot of public keys only. null keeps the list private.
  following: string[] | null;
};
export type PublicProfile = Omit<ProfileDraft, "featured"> & {
  id: string | null;
  name: string | null;
  featured: { id: string; caption: string; post: Post | null }[];
  posts: Post[];
  next: Cursor | null;
};

export function isProfilePost(post: Post) {
  return (
    !post.metadata.source &&
    post.body.startsWith('<!--mdt-display:{"profile_v1":')
  );
}

// Verified handles can exceed the local contact name's 80-byte limit. Keep
// the full handle in the profile and shorten only the saved display label.
export function followAuthor(author: string, name: string, enabled: boolean) {
  const { read } = new TextEncoder().encodeInto(name, new Uint8Array(80));
  return invoke("follow", { author, name: name.slice(0, read), enabled });
}

// Comparison only needs the viewer's interests. Repeated pages only need the
// next posts. Both paths can skip loading all three selected documents.
export function readProfile(
  author: string,
  cursor?: Cursor | null,
  summary = false,
) {
  return invoke<PublicProfile>("public_profile", {
    author,
    cursor: cursor ?? null,
    summary,
  });
}

// Deliberately send only editable fields. In particular, never serialize local
// display names, loaded posts or other fields from a reader's profile page.
export function publishProfile(profile: ProfileDraft, previous: string | null) {
  const { bio, now, interests, url, theme, featured, following } = profile;
  return invoke<PublicProfile>("publish_profile", {
    previous,
    profile: {
      bio,
      now,
      interests,
      url,
      theme,
      featured: featured.map(({ id, caption }) => ({ id, caption })),
      following,
    },
  });
}

export const rootOf = (p: Post) => p.metadata.revision?.root ?? p.id;
