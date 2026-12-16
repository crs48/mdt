import assert from 'node:assert/strict';
import test from 'node:test';
import { channelPosts, channels, people, polls, tally } from '../src/lib/playground.ts';

test('The question and chart share a single, replaceable vote', () => {
  for (const poll of polls) {
    const baseline = tally(poll);
    assert.equal(baseline.total, 9);
    for (const [i, [, , friend, comment]] of poll.choices.entries()) {
      const result = tally(poll, i);
      assert.ok(friend in people && comment.length);
      assert.equal(result.total, baseline.total + 1);
      assert.deepEqual(
        result.counts,
        baseline.counts.map((n, j) => n + Number(i === j)),
      );
      assert.equal(
        result.percentages.reduce((sum, p) => sum + p, 0),
        100,
      );
    }
    assert.deepEqual(tally(poll), baseline);
  }
});

test('Every sample channel has unique bookmarks and matching Vibe examples', () => {
  assert.equal(new Set(channelPosts.map(post => post.id)).size, channelPosts.length);
  for (const { tag, posts, recap, draft } of channels) {
    assert.ok(posts.length && recap && draft);
    for (const { author } of posts) {
      assert.ok(author in people);
      assert.ok(channelPosts.some(post => post.tag === tag && post.author === author));
    }
  }
});
