// Higher priority sorts first. Equal priorities use newest post, then stable ID.
// Each function scores a single post. Visibility and moderation are handled separately.
export const feedRules = {
  friends: {
    name: "Friends",
    description:
      "Unanswered requests come first. A reply returns a request to time order.",
    moderation:
      "Members choose whom to mute. A host can hide an off-topic post from this circle. Members can see the reason.",
    hostHideReason: "Outside this circle’s topic",
    priority: (post) =>
      Number(post.kind === "request" && !post.closed && post.replies === 0),
    reason: "Waiting for a first reply",
  },
  salon: {
    name: "Nikki’s AI salon",
    description:
      "Open questions with differing views come first. Each view keeps its reason.",
    moderation:
      "A facilitator can suggest common ground. Each participant decides whether the summary represents their view.",
    priority: (post) =>
      Number(
        post.kind === "question" && !post.closed && post.positions.length >= 2,
      ),
    reason: "An open disagreement",
  },
  oakland: {
    name: "Oakland Friends",
    description:
      "Upcoming invitations and requests with a deadline come first, earliest deadline first.",
    moderation:
      "The organizer can close a fulfilled request or an invitation that has ended.",
    priority: (post, now) =>
      Number(
        !post.closed &&
          ["invitation", "request"].includes(post.kind) &&
          post.deadline > now,
      ),
    orderWithinPriority: (a, b) => a.deadline - b.deadline,
    reason: "Upcoming deadline",
  },
};

export function rankFeed(posts, rule, now) {
  return [...posts].sort((a, b) => {
    const priorityA = rule.priority(a, now);
    const priorityB = rule.priority(b, now);
    return (
      priorityB - priorityA ||
      (priorityA > 0 && rule.orderWithinPriority?.(a, b)) ||
      b.created - a.created ||
      a.id.localeCompare(b.id)
    );
  });
}
