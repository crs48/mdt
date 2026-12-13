import type { Credits } from "./display";
export function Byline({ text, credits }: { text: string; credits: Credits }) {
  return (
    <details className="byline">
      <summary>Written by {credits.authors.join(", ")} · Line credits</summary>
      <p>
        Contributor names are self-reported. The publisher signs this record.
      </p>
      {text.split("\n").map(
        (line, i) =>
          line.trim() && (
            <div key={i}>
              <small>{i + 1}</small>
              <span>{line}</span>
              <strong>
                {credits.lines[i]?.map((id) => credits.authors[id]).join(", ")}
              </strong>
            </div>
          ),
      )}
    </details>
  );
}
