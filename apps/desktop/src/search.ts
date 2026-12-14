import { relation } from "./relations";
import { strip } from "./display";
import type { Post } from "./types";

// Only known operators are special. Pasted URLs and literal colons stay searchable.
export function parseSearch(query: string) {
  const tests: ((p: Post) => boolean)[] = [];
  const words: string[] = [];
  for (const part of query.split(/\s+/)) {
    const [, op, value] = /^(from|via):(.+)$/.exec(part) ?? [];
    if (op === "from")
      tests.push(({ metadata: m }) =>
        [m.name, m.author, m.source?.account].some((s) =>
          s?.toLowerCase().includes(value),
        ),
      );
    else if (op === "via")
      tests.push(
        ({ metadata: m }) =>
          (m.source?.platform ?? "mdt").toLowerCase() === value,
      );
    else if (["is:bookmark", "is:like", "is:repost", "is:quote"].includes(part))
      tests.push((p) => relation(p)?.kind === part.slice(3));
    else if (/^mdt:\/\/post\/[a-f0-9]{64}$/.test(part))
      tests.push((p) => p.id === part.slice(-64));
    else if (part === "is:reply") tests.push((p) => !!p.metadata.reply_to);
    else if (["has:audio", "has:video", "has:image", "has:file"].includes(part))
      tests.push((p) =>
        p.metadata.attachments.some((a) =>
          part === "has:file"
            ? !/^(audio|video|image)\//.test(a.mime)
            : a.mime.startsWith(part.slice(4) + "/"),
        ),
      );
    else if (part === "has:media")
      tests.push((p) => !!p.metadata.attachments.length);
    else if (part === "has:link")
      tests.push((p) => /https?:\/\//i.test(strip(p.body)));
    else words.push(part);
  }
  const phrase = words.join(" ");
  return {
    phrase,
    matches: (p: Post) =>
      tests.every((test) => test(p)) &&
      (!phrase ||
        [p.metadata.name, strip(p.body), p.metadata.source?.account].some((t) =>
          t?.toLowerCase().includes(phrase),
        )),
  };
}
