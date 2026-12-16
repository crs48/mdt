import assert from "node:assert/strict";
import test from "node:test";
import { examplePosts, exampleTime } from "../src/example-posts.js";
import { feedRules, rankFeed } from "../src/feed-rules.js";

function orderedIds(rule, posts = examplePosts, clock = exampleTime) {
  return rankFeed(posts, rule, clock).map((post) => post.id);
}

test("the same five posts have a distinct first result under each rule", () => {
  assert.deepEqual(orderedIds(feedRules.friends), [
    "listen",
    "music",
    "walk",
    "tutors",
    "borrow",
  ]);
  assert.deepEqual(orderedIds(feedRules.salon), [
    "tutors",
    "music",
    "walk",
    "listen",
    "borrow",
  ]);
  assert.deepEqual(orderedIds(feedRules.oakland), [
    "walk",
    "borrow",
    "music",
    "listen",
    "tutors",
  ]);
});

test("answering an open request returns it to time order", () => {
  const replied = examplePosts.map((post) =>
    post.id === "listen" ? { ...post, replies: 1 } : post,
  );
  assert.deepEqual(orderedIds(feedRules.friends, replied), [
    "music",
    "walk",
    "listen",
    "tutors",
    "borrow",
  ]);
});

test("resolved questions and questions with a single view stay in time order", () => {
  const question = examplePosts.find((post) => post.id === "tutors");
  for (const fields of [
    { closed: true },
    { positions: ["One view"] },
    { kind: "note" },
  ]) {
    assert.equal(
      feedRules.salon.priority({ ...question, ...fields }, exampleTime),
      0,
    );
  }
});

test("closing a timed post or reaching its deadline removes its boost", () => {
  const walk = examplePosts.find((post) => post.id === "walk");
  assert.equal(
    orderedIds(feedRules.oakland, examplePosts, walk.deadline)[0],
    "borrow",
  );
  assert.equal(
    feedRules.oakland.priority({ ...walk, closed: true }, exampleTime),
    0,
  );
  assert.equal(
    feedRules.oakland.priority({ ...walk, deadline: null }, exampleTime),
    0,
  );
});

test("ties use a stable ID and sorting preserves the input", () => {
  const source = Object.freeze(
    ["b", "a"].map((id) => ({ ...examplePosts[0], id })),
  );
  assert.deepEqual(orderedIds(feedRules.friends, source), ["a", "b"]);
  assert.deepEqual(
    source.map((post) => post.id),
    ["b", "a"],
  );
});
