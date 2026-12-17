// Node 24+ · node --test tests/desktop/discover-rank.mjs
import assert from "node:assert/strict";
import { test } from "node:test";
import {
  classify,
  rank,
  suggestInterests,
} from "../../apps/desktop/src/discover/rank.ts";

const id = (n) => n.toString(16).padStart(64, "0");
const post = (n, body, author = "writer", extra = {}) => ({
  id: id(n),
  body,
  metadata: {
    author,
    name: author,
    created_at: n,
    source: null,
    reply_to: null,
    ...extra,
  },
});
const ids = (rows) => rows.map((r) => r.post.id);

test("a question, ask, offer and invitation can share one post", () => {
  const sample = post(
    1,
    "Come join us for community film night. Could anyone lend a projector? Happy to teach you to sew.",
  );
  const labels = classify(sample);
  assert.deepEqual(labels.intents, ["ask", "question", "offer", "invitation"]);
  assert.deepEqual(labels.topics, ["community", "film"]);
  for (const key of [...labels.topics, ...labels.intents]) {
    assert.ok(labels.evidence[key]);
    assert.ok(sample.body.includes(labels.evidence[key]));
  }
  assert.deepEqual(
    classify(post(2, "Use my projector for the film.")).intents,
    [],
  );
  assert.deepEqual(
    classify(post(3, "Use my discount code to get 20% off!")).intents,
    ["promotion"],
  );
  assert.deepEqual(
    classify(
      post(4, "Coffee or tea", "writer", {
        interaction: { kind: "question", prompt: "Coffee or tea" },
      }),
    ).intents,
    ["question"],
  );
  assert.deepEqual(classify(post(5, "🦋")).intents, []);
});

test("cards, URLs and legacy X aliases don't imply topics or questions", () => {
  const sample = post(
    1,
    '<!--mdt-display:{"title":"Anyone know AI?"}-->\n\n[@garden](mdt://alias/x/' +
      id(4) +
      "?account=42) https://example.org/health?promotion=1",
  );
  const { topics, intents } = classify(sample);
  assert.deepEqual(topics, []);
  assert.deepEqual(intents, ["share"]);
  assert.deepEqual(
    rank([sample], { exclude: ["garden", "promotion", "health", "ai"] }).forYou
      .length,
    1,
  );
});

test("a stranger can be introduced in both directions, even with overlapping pages", () => {
  const posts = [
    post(1, "Here is a sketch.", "new"),
    post(2, "Thank you.", "Mira", { reply_to: id(1) }),
    post(3, "How did you start?", "other", { reply_to: id(2) }),
    post(4, "An old chair.", "fourth"),
    post(5, `[Quote](mdt://post/${id(4)})\n\nNice.`, "Mira"),
    post(6, "The sun.", "sixth"),
    post(7, `[Repost](mdt://post/${id(6)})`, "Mira"),
    post(8, "Own post", "self"),
    post(9, `[Bookmark](mdt://post/${id(1)})`),
    post(10, `[Like](mdt://post/${id(1)}/${id(2)}/${id(1)})`),
    post(11, "Unconnected."),
  ];
  const results = rank([...posts, ...posts], {
    self: "self",
    following: ["Mira"],
  });
  assert.deepEqual(ids(results.around), [6, 4, 3, 1].map(id));
  // Posts 1 and 3 belong to the same thread, so 11 gets a turn in between.
  assert.deepEqual(ids(results.forYou), [6, 4, 3, 11, 1].map(id));
  assert.match(results.around.at(-1).reasons[0], /Mira replied/);
  assert.equal(results.around.at(-1).score, 2);
  assert.equal(rank(posts).around.length, 0);
  assert.equal(
    rank(posts, { following: ["Mira"], exclude: ["thank you"] }).around.length,
    2,
  );
});

test("consistent exclusions, word boundaries, overrides and correction by exact ID", () => {
  const posts = [
    post(1, "rain"),
    post(2, "AI"),
    post(3, "Thank you."),
    post(4, "Hello", "writer", { withdrawal: { root: id(99) } }),
  ];
  const labels = {
    [id(3)]: { intents: ["offer"], topics: ["community"], evidence: {} },
  };
  const options = { labels, include: ["AI"], more: ["offer"], less: ["rain"] };
  assert.deepEqual(
    rank(posts, options).forYou.map((r) => [r.post.id, r.score]),
    [
      [id(3), 6],
      [id(2), 4],
      [id(1), -8],
    ],
  );
  const result = rank(posts, { ...options, exclude: ["Community"] });
  assert.deepEqual(ids(result.forYou), [2, 1].map(id));
  assert.deepEqual(ids(result.surprise), [id(2)]);
  assert.equal(result.people.length, 0);
  assert.equal(
    rank([post(5, "home GROWN wheat")], { include: ["home-grown"] }).forYou[0]
      .score,
    4,
  );
});

test("private save weighting is reversible, capped and expires", () => {
  const week = 7 * 86400000;
  const t = 1_800_000_000_000;
  const posts = [
    post(1, "handpan music"),
    post(2, "a piano"),
    post(3, "a concert"),
    post(4, "gardening"),
  ];
  const options = { saves: { [id(1)]: t }, now: t };
  const score = (extra = {}, n = 2) =>
    rank(posts, { ...options, learn: true, ...extra }).forYou.find(
      (r) => r.post.id === id(n),
    ).score;
  assert.equal(score({ learn: false }), 0);
  assert.equal(score(), 1);
  assert.equal(score({}, 1), 0);
  assert.equal(score({}, 4), 0);
  assert.equal(score({ now: t + week }), 0.5);
  assert.equal(score({ now: t + week * 4 }), 0);
  assert.equal(score({ now: t - 1 }), 0);
  assert.equal(score({ saves: {} }), 0);
  assert.equal(score({ saves: { ...options.saves, [id(3)]: t } }), 1);
  assert.ok(score({ include: ["music"], less: ["music"] }) < 0);
  assert.equal(score({ exclude: ["handpan"] }), 0);
});

test("people suggestions need different threads and actual evidence", () => {
  const author = "Suki";
  const pair = [
    post(1, "my piano", author),
    post(2, "music", author, { reply_to: id(1) }),
  ];
  const opts = { include: ["music"] };
  assert.equal(rank(pair, opts).people.length, 0);
  const full = [
    ...pair,
    post(3, "more piano", author, { reply_to: id(2) }),
    post(4, "a concert", author),
  ];
  assert.equal(rank(full).people.length, 0);
  assert.equal(rank(full.slice(0, 3), opts).people.length, 0);
  assert.equal(rank(full, opts).people[0].posts.length, 2);
  assert.equal(rank(full, { ...opts, following: [author] }).people.length, 0);
});

test("variety and seeded surprises preserve stable, reproducible results", () => {
  const posts = Array.from({ length: 24 }, (_, i) =>
    post(i + 1, i >= 12 ? "Music" : "Zines", i >= 12 ? "prolific" : "new" + i),
  );
  const opts = { include: ["music"], seed: 123 };
  const first = rank(posts, opts);
  assert.equal(first.forYou.length, 24);
  assert.equal(
    first.forYou
      .slice(0, 10)
      .filter((r) => r.post.metadata.author === "prolific").length,
    2,
  );
  assert.deepEqual(
    ids(first.surprise),
    ids(rank([...posts].reverse(), opts).surprise),
  );
  assert.notDeepEqual(
    ids(first.surprise),
    ids(rank(posts, { ...opts, seed: 2 }).surprise),
  );
  assert.equal(first.surprise[0].score, 0);
});

test("local archive replay keeps all posts, aggregates topics and never suggests its owner", () => {
  const source = { platform: "x", account: "private" };
  const posts = Array.from({ length: 10_000 }, (_, i) =>
    post(
      i + 1,
      i % 2 === 0
        ? "I remember my first guitar. Happy to teach you."
        : "I think shared housing is worth exploring. @secret https://art.example/ai",
      "owner",
      { source },
    ),
  );
  const interests = suggestInterests([
    ...posts,
    posts[0],
    post(11_000, "Only one film"),
  ]);
  assert.deepEqual(interests, [
    { topic: "housing", count: 5000 },
    { topic: "music", count: 5000 },
  ]);
  const result = rank(posts, {
    self: "owner",
    includeSelf: true,
    include: ["music"],
  });
  assert.equal(result.forYou.length, 10_000);
  assert.equal(result.forYou[0].score, 4);
  assert.deepEqual(result.people, []);
  assert.equal(rank(posts.slice(0, 3), { self: "owner" }).forYou.length, 0);
});

test("Community Archive people are distinct from the local importing profile", () => {
  const pair = (n, author, platform) => [
    post(n, "My guitar", author, { source: { platform } }),
    post(n + 1, "Come play piano", author, { source: { platform } }),
  ];
  const sample = [
    ...pair(1, "ca:alice", "community-archive"),
    ...pair(3, "ca:bob", "community-archive"),
    ...pair(5, "ca:unrelated", "x"),
    ...pair(7, "local", "community-archive"),
    ...pair(9, "local", "x"),
  ];
  const result = rank(sample, { include: ["music"] });
  assert.deepEqual(
    result.people.map((person) => person.author),
    ["ca:bob", "ca:alice"],
  );
});

test("long mixed-subject posts keep intent evidence within the cache limits", () => {
  const labels = classify(
    post(
      123,
      "Design housing art community film music relationships family spirituality coding writing UX politics conscious food camping travel science friends health gardening. Could anyone share a book? Join me for dinner.",
    ),
  );
  assert.equal(labels.topics.length, 16);
  assert.equal(Object.keys(labels.evidence).length, 10);
  for (const intent of labels.intents) assert.ok(labels.evidence[intent]);
});
