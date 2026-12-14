// node --test tests/desktop/notes.mjs (Node 24+)
import assert from "node:assert/strict";
import test from "node:test";
import {
  analyzeTranscript,
  resolveSuggestions,
} from "../../apps/desktop/src/clips/notes.ts";

const lines = [
  { speaker: "host", start: 100, end: 800, text: "Can we start?" },
  { speaker: "guest", start: 900, end: 3000, text: "Let's try." },
  { speaker: "host", start: 123000, end: 126000, text: "Later." },
];
const sample = {
  notes: ["An experiment"],
  posts: [],
  quotes: [1, 1, 8],
  clips: [
    { first: 0, last: 1, title: "Start", start: 99, end: 101 },
    { first: 0, last: 2, title: "Too long" },
    { first: 0, last: 6, title: "Out of bounds" },
    { first: 2, last: 1, title: "Backwards" },
  ],
};

test("quotes and times come exclusively from source lines", () => {
  const analysis = resolveSuggestions(JSON.stringify(sample), lines);
  assert.deepEqual(analysis.quotes, [lines[1]]);
  assert.deepEqual(analysis.clips, [{ start: 100, end: 3000, title: "Start" }]);
});

test("rejects invented quotes and invalid output", () => {
  assert.throws(
    () =>
      resolveSuggestions(
        JSON.stringify({ ...sample, quotes: ["I said it."] }),
        lines,
      ),
    /incomplete/,
  );
  assert.throws(() => resolveSuggestions("bad output", lines), /unreadable/);
});

test("no native call before consent and captions", async () => {
  await assert.rejects(analyzeTranscript("codex", lines, false), /approve/);
  await assert.rejects(analyzeTranscript("local", [], true), /transcript/);
});
