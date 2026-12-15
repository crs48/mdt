import { invoke } from "@tauri-apps/api/core";
import { z } from "zod";

export type NotesProvider = "local" | "codex" | "claude";
type Line = { start: number; end: number; speaker: string; text: string };

export type Analysis = {
  notes: string[];
  posts: string[];
  quotes: Line[];
  clips: { start: number; end: number; title: string }[];
};

const index = z.number().int().nonnegative();
const prose = z.string().trim().min(1).max(2000);
const suggestions = z.object({
  notes: z.array(prose).max(12),
  posts: z.array(prose).max(6),
  quotes: z.array(index).max(12),
  clips: z
    .array(z.object({ first: index, last: index, title: prose.max(200) }))
    .max(12),
});

// The model selects caption IDs. It never authors a timestamp, speaker, or
// quotation. Always check the original audio before publishing a caption.
export function resolveSuggestions(
  answer: string,
  lines: readonly Line[],
): Analysis {
  let raw: unknown;
  try {
    const text = answer
      .trim()
      .replace(/^\x60{3}(?:json)?\s*/i, "")
      .replace(/\s*\x60{3}$/, "");
    raw = JSON.parse(text);
  } catch {
    throw new Error(
      "The model returned unreadable notes. Try a different model.",
    );
  }
  const parsed = suggestions.safeParse(raw);
  if (!parsed.success)
    throw new Error(
      "The model returned incomplete notes. Try a different model.",
    );
  const { notes, posts, quotes, clips } = parsed.data;
  const result: Analysis = {
    notes,
    posts,
    quotes: [...new Set(quotes)].flatMap((id) =>
      lines[id] ? [lines[id]] : [],
    ),
    clips: [],
  };
  for (const { first, last, title } of clips) {
    if (first > last || !lines[first] || !lines[last]) continue;
    const start = lines[first].start;
    const end = lines[last].end;
    if (end <= start || end - start > 120000) continue;
    result.clips.push({ start, end, title });
  }
  if (
    !notes.length &&
    !posts.length &&
    !result.quotes.length &&
    !result.clips.length
  )
    throw new Error("No usable suggestions yet. Try a longer conversation.");
  return result;
}

export async function analyzeTranscript(
  provider: NotesProvider,
  lines: readonly Line[],
  consent: boolean,
): Promise<Analysis> {
  if (!consent) throw new Error("Both participants must approve analysis.");
  if (!lines.length) throw new Error("Wait for a transcript before analyzing.");
  // Freeze the analyzed version even if new captions arrive during inference.
  const snapshot = lines
    .map(({ start, end, speaker, text }) => ({
      start,
      end,
      speaker,
      text,
    }))
    .sort((a, b) => a.start - b.start);
  const answer = await invoke<string>("clip_notes", {
    provider,
    lines: snapshot,
    consent,
  });
  return resolveSuggestions(answer, snapshot);
}
