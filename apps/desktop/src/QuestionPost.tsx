import { invoke } from "@tauri-apps/api/core";
import {
  ArrowRight,
  ArrowUpRight,
  ChartNoAxesColumn,
  Check,
  Circle,
  MessageCircleQuestion,
  MessagesSquare,
  Square,
} from "lucide-react";
import { useEffect, useMemo, useState, type ReactNode } from "react";
import type { Destination } from "./Questions";
import type { Question } from "./questionPages";
import { PostContent } from "./PostContent";
import { Button } from "./components/ui";
import {
  promptProse,
  questionContent,
  questionLink,
  stripPromptHeading,
} from "./questionMarker";
import type { Post, Snapshot } from "./types";
import "./question-post.css";

type Badge = {
  title: string;
  total: number;
  answered: boolean;
  prompt: Question["prompt"];
  askers: number;
  instances: number;
};
type Badges = Record<string, Badge>;

export function useQuestionPosts(
  snapshot: Snapshot | undefined,
  open: (destination: Destination) => void,
  rows: Post[] = snapshot?.feed.posts ?? [],
) {
  const feed = snapshot?.feed.posts;
  const contacts = snapshot?.contacts;
  const known = useMemo(
    () => [
      ...(contacts ?? []).map(({ author, name }) => [author, name] as const),
      ...(feed ?? []).map(({ metadata: m }) => [m.author, m.name] as const),
    ],
    [contacts, feed],
  );
  // The reading pane frequently changes conversation context. Reuse results
  // until the set of linked questions changes or we get a fresh feed snapshot.
  const key = useMemo(
    () => [...new Set(rows.map(questionLink).filter(Boolean))].sort().join(","),
    [rows],
  );
  const [badges, setBadges] = useState<Badges>({});
  useEffect(() => {
    if (!key) return;
    let active = true;
    async function load() {
      const ids = key.split(",");
      const next: Badges = {};
      for (let i = 0; active && i < ids.length; i += 100) {
        const page = await invoke<Badges>("question_badges", {
          ids: ids.slice(i, i + 100),
        });
        Object.assign(next, page);
      }
      if (active) setBadges(next);
    }
    // A failed projection must not hide the signed Markdown or imply zero answers.
    void load().catch(() => {
      if (active) setBadges({});
    });
    return () => {
      active = false;
    };
  }, [key, feed]);
  return { open, badges, known };
}

export type QuestionTools = ReturnType<typeof useQuestionPosts>;

export function questionCommands(open: QuestionTools["open"]) {
  return [
    {
      id: "ask",
      label: "Ask a question or create a poll",
      detail: "Questions",
      keywords: ["new", "vote", "write"],
      run: () => open({ ask: true }),
    },
    {
      id: "answer",
      label: "Answer questions",
      detail: "Unanswered",
      keywords: ["poll", "vote", "queue"],
      run: () => open({ queue: true }),
    },
  ];
}

export function QuestionFormats({
  parent,
  disabled,
  open,
}: {
  parent?: Post;
  disabled: boolean;
  open: QuestionTools["open"];
}) {
  const answering = parent && questionLink(parent) === parent.id;
  return (
    <>
      <Button
        variant="ghost"
        disabled={disabled}
        aria-label={answering ? "Answer instead" : "Ask a question"}
        onClick={() =>
          open(
            answering ? { id: parent.id } : { ask: true, mode: "text", parent },
          )
        }
      >
        <MessageCircleQuestion size={14} />
        {answering ? "Answer instead" : "Question"}
      </Button>
      <Button
        variant="ghost"
        disabled={disabled}
        aria-label="Create a poll"
        onClick={() => open({ ask: true, mode: "single", parent })}
      >
        <ChartNoAxesColumn size={14} />
        Poll
      </Button>
    </>
  );
}

export function QuestionPost({
  post,
  questions: { open, badges },
  full = false,
  excerpt = false,
  children,
}: {
  post: Post;
  questions: QuestionTools;
  full?: boolean;
  excerpt?: boolean;
  children: ReactNode;
}) {
  const id = questionLink(post);
  if (!id) return children;
  const badge = badges[id];
  const answer = id !== post.id;
  const report = answer && post.metadata.interaction?.kind === "poll_report";
  const prompt =
    post.metadata.interaction?.kind === "question"
      ? post.metadata.interaction
      : undefined;
  const mode = (prompt ?? badge?.prompt)?.mode;
  const poll = !!mode && mode !== "text";
  const Icon =
    report || (!answer && poll)
      ? ChartNoAxesColumn
      : answer
        ? MessagesSquare
        : MessageCircleQuestion;
  const kind = report
    ? "Poll report"
    : answer
      ? "Answer"
      : poll
        ? "Poll"
        : "Question";
  const view = () => open(report ? { id, report: post } : { id });
  if (excerpt)
    return (
      <div className="question-excerpt">
        <button onClick={view}>
          <Icon size={13} />
          {kind}
        </button>
        {children}
      </div>
    );

  // A hand-written draft may omit the readable list. The signed options
  // still render, and promptProse removes only an exact duplicate list.
  const options = prompt?.options ?? [];
  const plain =
    prompt &&
    !!badge &&
    !post.metadata.attachments.length &&
    !post.body.startsWith("<!--mdt-display:");
  const body = prompt ? questionContent(post) : "";
  const heading =
    prompt && (plain || stripPromptHeading(body, prompt.prompt) === body);
  const prose =
    plain && stripPromptHeading(promptProse(post, options), prompt.prompt);
  const choices = plain && badge && options.length > 0;
  const multiple = prompt?.mode === "multiple";
  const Mark = multiple ? Square : Circle;
  const context = answer && badge?.prompt.prompt;
  const { name, author } = post.metadata;

  return (
    <section className="question-post" aria-label={kind}>
      <div className="question-meta">
        <button onClick={view}>
          <Icon size={14} />
          {kind}
          {context ? (
            <span>{context}</span>
          ) : (
            prompt && (
              <span>
                {prompt.scope === "independent"
                  ? "Separate answers"
                  : badge && badge.instances > 1
                    ? "Shared across " +
                      badge.instances.toLocaleString() +
                      " posts"
                    : "Shared"}
                {choices && !badge.answered
                  ? multiple
                    ? " · Pick several"
                    : " · Pick one"
                  : ""}
              </span>
            )
          )}
        </button>
      </div>
      {heading && <h3 className="question-title">{prompt.prompt}</h3>}
      {plain
        ? prose && <PostContent body={prose} attachments={[]} full={full} />
        : children}
      {choices && (
        <div className="question-options">
          {options.slice(0, full ? undefined : 4).map((option) => (
            <button
              className="question-option"
              key={option.id}
              aria-label={option.label}
              aria-haspopup="dialog"
              onClick={() =>
                open(badge.answered ? { id } : { id, choice: option.id })
              }
            >
              {!badge.answered && <Mark size={13} />}
              {option.label}
            </button>
          ))}
          {!full && options.length > 4 && (
            <button className="question-more" onClick={view}>
              +{options.length - 4} more
            </button>
          )}
        </div>
      )}
      <div className="question-links">
        <button onClick={view}>
          {report ? (
            "Compare results"
          ) : answer ? (
            poll ? (
              "View poll"
            ) : (
              "View question"
            )
          ) : badge?.answered ? (
            <>
              <Check size={14} />
              Your answer
            </>
          ) : (
            "Answer"
          )}
          <ArrowRight size={13} />
        </button>
        {!answer && badge && (
          <button onClick={view} title="Public answers on this device">
            {badge.total.toLocaleString()}{" "}
            {badge.total === 1 ? "local response" : "local responses"}
          </button>
        )}
        {!report && (
          <button
            className="question-profile"
            onClick={() =>
              open({ person: author, section: answer ? "answered" : "asked" })
            }
          >
            <span>
              {name}’s {answer ? "answers" : "questions"}
            </span>
            <ArrowUpRight size={13} />
          </button>
        )}
      </div>
    </section>
  );
}
