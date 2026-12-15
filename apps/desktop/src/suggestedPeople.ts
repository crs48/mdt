import type { Post, Snapshot } from "./types";
import type { relation } from "./relations";

export type Suggestion = {
  post: Post;
  via: string;
  action: "replied to" | "quoted" | "reposted";
  sources: Set<string>;
};

function unrestricted(post: Post) {
  const { source, withdrawal, revision, feedback } = post.metadata;
  return (
    !source &&
    !withdrawal &&
    !revision &&
    !feedback &&
    !post.body.startsWith("<!-- mdt.audience ")
  );
}

export async function suggestedPeople(
  { author, contacts, feed }: Pick<Snapshot, "author" | "contacts" | "feed">,
  resolvePublic: (ids: string[]) => Promise<Post[]>,
  classify: typeof relation,
): Promise<Suggestion[]> {
  const known = new Map(contacts.map((c) => [c.author, c.name]));
  const links: {
    from: string;
    to: string;
    action: Suggestion["action"];
  }[] = [];
  // Only outgoing interactions by followed authors count. Keep the native
  // lookup within its 100-ID limit even if feed pages grow in the future.
  for (const post of feed.posts.slice(0, 50)) {
    const { author: via, reply_to } = post.metadata;
    if (via === author || !known.has(via) || !unrestricted(post)) continue;
    if (reply_to) {
      links.push({ from: post.id, to: reply_to, action: "replied to" });
    } else {
      const ref = classify(post);
      if (ref?.kind === "quote" || ref?.kind === "repost")
        links.push({
          from: post.id,
          to: ref.id,
          action: ref.kind === "quote" ? "quoted" : "reposted",
        });
    }
  }
  if (!links.length) return [];

  // Being present in a local feed does not establish public visibility.
  // Require both signed IDs to pass the same native publication check.
  const ids = new Set(links.flatMap(({ from, to }) => [from, to]));
  const posts = await resolvePublic([...ids]);
  const visible = new Map(posts.map((p) => [p.id, p]));
  const people = new Map<string, Suggestion>();
  for (const { from, to, action } of links) {
    const interaction = visible.get(from);
    const post = visible.get(to);
    if (!interaction || !unrestricted(interaction)) continue;
    const via = interaction.metadata.author;
    const name = known.get(via);
    if (via === author || name === undefined) continue;
    if (
      !post ||
      post.metadata.reply_to ||
      !unrestricted(post) ||
      classify(post)
    )
      continue;
    const candidate = post.metadata.author;
    if (candidate === author || known.has(candidate)) continue;
    const row = people.get(candidate);
    if (row) {
      row.sources.add(via);
    } else {
      people.set(candidate, {
        post,
        via: name,
        action,
        sources: new Set([via]),
      });
    }
  }
  // Keep the most recent example, prioritizing distinct contacts over volume.
  return [...people.values()].sort((a, b) => b.sources.size - a.sources.size);
}
