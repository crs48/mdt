import { z } from "zod";

const slug = z.string().regex(/^[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?$/);
const descriptor = z.object({
  community: slug,
  origin: z.string().max(320).optional(),
  key: z.string().regex(/^[0-9a-f]{64}$/),
  description: z.string().max(240),
  required_tag: slug.nullable(),
  members_only: z.boolean(),
  content: z.boolean(),
});

export type Community = z.infer<typeof descriptor> & { origin: string };

// The directory is a set of hints. Never fetch from another origin or add
// unvalidated directory text to a link or shell command.
export function communities(data: unknown, here: string): Community[] {
  const seen = new Set<string>();
  return z
    .array(descriptor)
    .max(33)
    .parse(data)
    .map((entry) => {
      const origin = (entry.origin || here).replace(/\/$/, "");
      const url = new URL(origin);
      const local =
        here.startsWith("http:") &&
        url.protocol === "http:" &&
        (/^127\./.test(url.hostname) || url.hostname === "[::1]");
      const id = [origin, entry.community].join("/");
      if (
        url.origin !== origin ||
        !/^[a-z0-9.:[\]-]+$/.test(url.hostname) ||
        (url.protocol !== "https:" && !local) ||
        seen.has(id)
      )
        throw new Error("Invalid tracker directory");
      seen.add(id);
      return { ...entry, origin };
    });
}
