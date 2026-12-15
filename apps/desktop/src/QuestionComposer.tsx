import { invoke } from "@tauri-apps/api/core";
import {
  AlignLeft,
  Check,
  ChevronLeft,
  ChevronRight,
  Circle,
  Globe2,
  Link2,
  MessageCircle,
  Plus,
  Square,
  UsersRound,
  X,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";
import type { Post, Prompt, QuestionMode } from "./types";
import { questionContent } from "./questionMarker";

export type QuestionMatch = {
  id: string;
  name: string;
  prompt: Prompt;
  total: number;
  askers: number;
  answered: boolean;
  exact: boolean;
};
export type QuestionDraft = {
  question: string;
  mode: QuestionMode;
  labels: string[];
  context: string;
  scope: Prompt["scope"];
  reuse?: QuestionMatch;
};

const modes = {
  text: "Written answer",
  single: "Pick one",
  multiple: "Pick several",
} as const;

// The match key includes every visible choice. Never let a delayed response
// from a previous prompt replace the candidate that the user selected.
function useMatches(
  prompt: string,
  mode: QuestionMode,
  options: Prompt["options"],
) {
  const key = prompt && JSON.stringify({ prompt, mode, options });
  const [state, set] = useState<{
    key: string;
    prompt: string;
    matches?: QuestionMatch[];
  }>();
  const [attempt, retry] = useState(0);
  useEffect(() => {
    if (!key) return;
    let live = true;
    const timer = setTimeout(() => {
      void invoke<QuestionMatch[]>("question_matches", JSON.parse(key)).then(
        (matches) => {
          if (live) set({ key, prompt, matches });
        },
        () => {
          if (live) set({ key, prompt });
        },
      );
    }, 180);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [key, prompt, attempt]);
  return {
    // Keep the panel in place as choices change, but drop the exact-match
    // label until the index has checked the new option set.
    matches:
      state?.prompt === prompt && prompt
        ? state.key === key
          ? state.matches
          : state.matches?.map((m) => ({ ...m, exact: false }))
        : undefined,
    failed: state?.key === key && !state.matches,
    retry: () => {
      set(undefined);
      retry((n) => n + 1);
    },
  };
}

function MatchedQuestion({
  match,
  preview = false,
}: {
  match: QuestionMatch;
  preview?: boolean;
}) {
  const { prompt, total, askers, name, answered } = match;
  const Mark = prompt.mode === "multiple" ? Square : Circle;
  return (
    <div className="q-matched">
      <strong>{prompt.prompt}</strong>
      {preview ? (
        <p className="q-match-preview">
          {modes[prompt.mode]}
          {prompt.options.length
            ? " · " + prompt.options.map((o) => o.label).join(" · ")
            : ""}
        </p>
      ) : (
        <>
          <small>{modes[prompt.mode]}</small>
          {prompt.options.map((o) => (
            <div className="q-static-option" key={o.id}>
              <Mark size={14} />
              {o.label}
            </div>
          ))}
        </>
      )}
      <small>
        <span>
          {name}
          {askers > 1 && " + " + (askers - 1).toLocaleString() + " more"}
        </span>
        <span>
          · {total.toLocaleString()} {total === 1 ? "answer" : "answers"} here
        </span>
        {answered && (
          <span className="q-match-answered">
            <Check size={14} /> You answered
          </span>
        )}
      </small>
    </div>
  );
}

function Matches({
  matches,
  reuse,
  separate,
}: {
  matches: QuestionMatch[];
  reuse: (match: QuestionMatch) => void;
  separate: () => void;
}) {
  const [index, show] = useState(0);
  const match = matches[index];
  return (
    <section className="q-match" aria-label="Existing questions">
      <div className="q-match-heading">
        <Link2 size={15} />
        <span aria-live="polite">
          {match.exact ? "Already asked" : "Similar question"}
        </span>
        {matches.length > 1 && (
          <div className="q-match-step">
            <button
              aria-label="Previous match"
              onClick={() =>
                show((index + matches.length - 1) % matches.length)
              }
            >
              <ChevronLeft size={15} />
            </button>
            {index + 1} / {matches.length}
            <button
              aria-label="Next match"
              onClick={() => show((index + 1) % matches.length)}
            >
              <ChevronRight size={15} />
            </button>
          </div>
        )}
      </div>
      <MatchedQuestion match={match} preview />
      <div className="q-match-actions">
        <button onClick={() => reuse(match)}>Ask this too</button>
        <button onClick={separate}>Ask separately</button>
      </div>
    </section>
  );
}

export function QuestionComposer({
  draft,
  change,
  parent,
  submit,
}: {
  draft: QuestionDraft;
  change: (draft: QuestionDraft) => void;
  parent?: Post;
  submit: (submission: {
    body: string;
    interaction: Prompt & { kind: "question" };
  }) => void;
}) {
  const { question, mode, labels, context, scope, reuse } = draft;
  const update = (patch: Partial<QuestionDraft>) =>
    change({ ...draft, ...patch });
  const [addingContext, addContext] = useState(!!context);
  const input = useRef<HTMLTextAreaElement>(null);
  const choices = useRef<HTMLInputElement[]>([]);
  const comment = useRef<HTMLTextAreaElement>(null);
  const options =
    mode === "text"
      ? []
      : labels.map((label, i) => ({ id: "o" + i, label: label.trim() }));
  const text = question.trim();
  const problem = options.some(
    (o) => new TextEncoder().encode(o.label).length > 120,
  )
    ? "Shorten each choice to 120 bytes."
    : options.some(
          (o, i) =>
            o.label && options.some((b, j) => i !== j && o.label === b.label),
        )
      ? "Give each choice a distinct name."
      : undefined;
  const matching = !reuse && scope === "shared" && !problem;
  const { matches, failed, retry } = useMatches(
    matching ? text : "",
    mode,
    options,
  );
  const valid =
    !!reuse || (!!text && !problem && options.every((o) => o.label));
  const preview = (match: QuestionMatch) => {
    update({ reuse: match });
    requestAnimationFrame(() => comment.current?.focus());
  };
  const edit = () => {
    update({ reuse: undefined });
    requestAnimationFrame(() => input.current?.focus());
  };
  const publish = () => {
    const prompt: Prompt = reuse
      ? { ...reuse.prompt, reuse_of: reuse.id }
      : { v: 1, prompt: text, mode, options, scope };
    submit({
      interaction: { ...prompt, kind: "question" },
      body: [
        "# " + prompt.prompt,
        context.trim(),
        prompt.options.map((o) => "- " + o.label).join("\n"),
      ]
        .filter(Boolean)
        .join("\n\n"),
    });
  };
  return (
    <div className="q-ask">
      <div className="q-ask-title">
        <h2>{reuse ? "Ask this too" : "Ask a question"}</h2>
        <small>
          <Globe2 size={14} /> Public
        </small>
      </div>
      {parent && (
        <blockquote>
          In reply to {parent.metadata.name}
          <p>{questionContent(parent).slice(0, 180)}</p>
        </blockquote>
      )}
      {reuse ? (
        <section className="q-match q-picked">
          <div className="q-match-heading">
            <Link2 size={15} /> Shared question
            <button onClick={edit}>Change</button>
          </div>
          <MatchedQuestion match={reuse} />
        </section>
      ) : (
        <>
          <div className="q-sharing">
            <div
              role="group"
              aria-label="Who shares answers?"
              className="q-scope"
            >
              <button
                aria-pressed={scope === "shared"}
                onClick={() => update({ scope: "shared" })}
              >
                <UsersRound size={15} /> Shared
              </button>
              <button
                aria-pressed={scope === "independent"}
                onClick={() => update({ scope: "independent" })}
              >
                <MessageCircle size={15} /> Separate
              </button>
            </div>
            <p>
              {scope === "shared"
                ? "One answer per person across identical shared questions."
                : "Only answers to this post count, even if the wording matches."}
            </p>
          </div>
          <textarea
            className="q-prompt"
            autoFocus
            rows={1}
            ref={input}
            aria-label="Question"
            placeholder="What are you curious about?"
            maxLength={300}
            value={question}
            onChange={(e) =>
              update({
                question: e.target.value.replace(
                  /[\p{Cc}\u2028\u2029]+/gu,
                  " ",
                ),
              })
            }
            onKeyDown={(e) => {
              if (
                e.key !== "Enter" ||
                e.ctrlKey ||
                e.metaKey ||
                e.nativeEvent.isComposing
              )
                return;
              e.preventDefault();
              if (options.length) choices.current[0]?.focus();
              else if (addingContext) comment.current?.focus();
              else addContext(true);
            }}
          />
          {matches?.length ? (
            <Matches
              key={matches.map((m) => m.id).join()}
              matches={matches}
              reuse={preview}
              separate={() => {
                update({ scope: "independent" });
                input.current?.focus();
              }}
            />
          ) : failed ? (
            <small role="alert">
              Couldn’t check for matching questions.
              <button onClick={retry}>Try again</button>
            </small>
          ) : null}
          <nav aria-label="Answer type">
            {(Object.keys(modes) as QuestionMode[]).map((id) => (
              <button
                key={id}
                aria-pressed={mode === id}
                onClick={() => update({ mode: id })}
              >
                {modes[id]}
              </button>
            ))}
          </nav>
          {options.map((o, i) => (
            <div className="q-row" key={o.id}>
              <span>{i + 1}</span>
              <input
                ref={(el) => {
                  if (el) choices.current[i] = el;
                }}
                aria-label={"Choice " + (i + 1)}
                maxLength={120}
                placeholder={"Choice " + (i + 1)}
                value={labels[i]}
                onChange={(e) =>
                  update({
                    labels: labels.map((l, j) =>
                      i === j ? e.target.value.replace(/\p{Cc}+/gu, " ") : l,
                    ),
                  })
                }
              />
              {options.length > 2 && (
                <button
                  aria-label={"Remove choice " + (i + 1)}
                  onClick={() =>
                    update({ labels: labels.filter((_, j) => i !== j) })
                  }
                >
                  <X size={15} />
                </button>
              )}
            </div>
          ))}
          {problem && <p role="alert">{problem}</p>}
        </>
      )}
      <div className="q-ask-tools">
        {!reuse && options.length > 0 && options.length < 20 && (
          <button
            onClick={() => {
              update({ labels: [...labels, ""] });
              requestAnimationFrame(() =>
                choices.current[labels.length]?.focus(),
              );
            }}
          >
            <Plus size={14} /> Add choice
          </button>
        )}
        {!addingContext && !reuse && (
          <button onClick={() => addContext(true)}>
            <AlignLeft size={14} /> Add context
          </button>
        )}
      </div>
      {(addingContext || reuse) && (
        <textarea
          ref={comment}
          aria-label="Question context"
          autoFocus={!context}
          maxLength={6000}
          placeholder={
            reuse ? "Why are you asking? (optional)" : "Add details in Markdown"
          }
          value={context}
          onChange={(e) => update({ context: e.target.value })}
        />
      )}
      <div className="q-publish">
        <p>
          {reuse
            ? "Your post starts a new discussion and shares the existing answers."
            : "People can revise their answers later."}
        </p>
        <button
          title="⌘ / Ctrl + Enter"
          aria-keyshortcuts="Meta+Enter Control+Enter"
          className="q-primary"
          disabled={!valid}
          onClick={publish}
        >
          Publish question<kbd aria-hidden="true">⌘ ↵</kbd>
        </button>
      </div>
    </div>
  );
}
