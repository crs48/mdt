import { AiBadge, aiCredit } from "./AiBadge";
import type { Attribution } from "./vibe-client";
import { z } from "zod";
import {
  Suggestions as Row,
  Suggestion,
} from "./components/ai-elements/suggestion";
import { DraftArtifact } from "./components/ai-elements/artifact";

// Both CLI and tool-capable models use the same limited, display-only vocabulary.
export const elementsSchema = z
  .object({
    suggestions: z
      .array(
        z
          .string()
          .trim()
          .min(1)
          .max(64)
          .regex(/^[^<>\p{C}]+$/u),
      )
      .max(3),
    choices: z
      .array(
        z
          .object({
            title: z.string().trim().min(1).max(36),
            text: z.string().trim().min(1).max(1200),
          })
          .strict(),
      )
      .max(3),
  })
  .strict();
export type Elements = z.infer<typeof elementsSchema>;
export function readElements(answer: string) {
  const block = answer.match(/```mdt-ui\s*([\s\S]*?)```\s*$/i);
  if (!block || block[1].length > 8000) return;
  try {
    return elementsSchema.safeParse(JSON.parse(block[1])).data;
  } catch {
    return;
  }
}
export function Choices({
  choices,
  attribution,
}: {
  choices: Elements["choices"];
  attribution?: Attribution;
}) {
  return (
    <div className="vd-choices">
      {choices.map(({ title, text }, i) => (
        <DraftArtifact key={i} title={i + 1 + " · " + title} text={text}>
          <AiBadge ai={[aiCredit(attribution)]} />
        </DraftArtifact>
      ))}
    </div>
  );
}
export function Suggestions({
  items,
  send,
}: {
  items: string[];
  send: (message: string) => void;
}) {
  if (!items.length) return null;
  return (
    <Row
      key={JSON.stringify(items)}
      className="vd-suggestions"
      role="group"
      aria-label="Suggested messages"
      onWheel={(e) => {
        if (Math.abs(e.deltaY) > Math.abs(e.deltaX))
          e.currentTarget.scrollLeft += e.deltaY;
      }}
    >
      {[...new Set(items)].map((text) => (
        <Suggestion key={text} suggestion={text} onClick={send} />
      ))}
    </Row>
  );
}
