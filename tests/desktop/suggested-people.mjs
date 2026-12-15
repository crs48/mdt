// node --test tests/desktop/suggested-people.mjs (Node 24+)
import assert from "node:assert/strict";
import test from "node:test";
import { suggestedPeople } from "../../apps/desktop/src/suggestedPeople.ts";

const post = (id, author, fields = {}) => ({
  id,
  body: "Hello!",
  metadata: { author, format: "mdt.post.v4", ...fields },
});
const reply = (id, author = "alice") =>
  post("r" + id + author, author, { reply_to: id });
const share = (kind, id, author = "alice") => ({
  ...post("s" + id + author, author),
  relation: { kind, id },
});
function suggest(posts, resolvePublic) {
  return suggestedPeople(
    {
      author: "me",
      contacts: [
        { author: "alice", name: "Alice" },
        { author: "bob", name: "Bob" },
      ],
      feed: { posts },
    },
    resolvePublic,
    (p) => p.relation,
  );
}

test("one lookup, ranked by distinct contacts, retaining the latest example", async () => {
  const posts = [
    reply("a"),
    reply("a"),
    share("quote", "b"),
    share("repost", "c", "bob"),
    reply("d"),
  ];
  const rows = await suggest(posts, async (ids) => {
    assert.deepEqual(ids, [
      "raalice",
      "a",
      "sbalice",
      "b",
      "scbob",
      "c",
      "rdalice",
      "d",
    ]);
    return [
      ...posts,
      post("a", "eva"),
      post("b", "liv"),
      post("c", "liv"),
      post("d", "eva"),
    ];
  });
  assert.deepEqual(
    rows.map((r) => [r.post.id, r.via, r.action, r.sources.size]),
    [
      ["b", "Alice", "quoted", 2],
      ["a", "Alice", "replied to", 1],
    ],
  );
});

test("a private local file on either side cannot produce a suggestion", async () => {
  const signal = reply("a");
  const target = post("a", "eva");
  for (const onlyPublicPost of [signal, target]) {
    const rows = await suggest([signal], async () => [onlyPublicPost]);
    assert.deepEqual(rows, []);
  }
});

test("never uses strangers, imported interactions, likes, bookmarks or self as signals", async () => {
  const rows = await suggest(
    [
      reply("a", "stranger"),
      reply("b", "me"),
      share("bookmark", "c"),
      share("like", "d"),
      { ...reply("e"), body: "<!-- mdt.audience malformed" },
      post("f", "alice", { reply_to: "g", source: {} }),
    ],
    () => assert.fail("no visible post lookup needed"),
  );
  assert.deepEqual(rows, []);
});

test("skip hidden, missing, circle, nested, imported and already-known targets", async () => {
  const targets = [
    post("a", "me"),
    post("b", "bob"),
    {
      ...post("c", "cara"),
      body: '<!-- mdt.audience {"id":"0123456789012345"} -->',
    },
    post("d", "dan", { reply_to: "unknown" }),
    post("e", "erin", { source: {} }),
    post("f", "felix", { withdrawal: {} }),
    post("g", "gail", { revision: {} }),
    share("repost", "j", "hal"),
    post("i", "ivy", { feedback: {} }),
  ];
  const posts = [reply("missing"), ...targets.map((p) => reply(p.id))];
  const rows = await suggest(posts, async () => [...posts, ...targets]);
  assert.deepEqual(rows, []);
});

test("at most 100 IDs across both sides of the public lookup", async () => {
  const posts = Array.from({ length: 60 }, (_, i) => reply(String(i)));
  let calls = 0;
  await suggest(posts, async (ids) => {
    calls++;
    assert.equal(ids.length, 100);
    return [];
  });
  assert.equal(calls, 1);
});
