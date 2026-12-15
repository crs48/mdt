import { strip, readDisplay, type Choices } from "./display";
import { ComposerEditor, prepare } from "./ComposerEditor";
function settings(body: string): Choices {
  const { layout, cards } = readDisplay(body);
  return { layout, links: cards?.map((c) => c.url) ?? [] };
}
import { questionContent } from "./questionMarker";
import { isProfilePost } from "./publicProfile";
import { lazy, Suspense, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Button, Textarea } from "./components/ui";
import type { Post } from "./types";

const Markdown = lazy(() =>
  import("./Markdown").then((module) => ({ default: module.Markdown })),
);
type Version = {
  id: string;
  created_at: number;
  status: string;
  reason: string;
  parents: string[];
  public: boolean;
};
type History = {
  root: string;
  author: string;
  heads: string[];
  heads_truncated: boolean;
  versions: Version[];
  next: string | null;
  withdrawn: boolean;
  withdrawals: string[];
};
const request = <T,>(value: object) =>
  invoke<T>("network_request", { request: value });
const short = (id: string) => `${id.slice(0, 8)}…${id.slice(-4)}`;

export function Revisions({
  post,
  author,
  onSaved,
  initiallyOpen = false,
}: {
  post: Post;
  author: string;
  onSaved: () => Promise<void>;
  initiallyOpen?: boolean;
}) {
  const [opened, setOpened] = useState(initiallyOpen);
  const [history, setHistory] = useState<History>();
  const [selected, setSelected] = useState<Post>(post);
  const [options, configure] = useState(() => settings(post.body));
  const [body, setBody] = useState(strip(post.body));
  const kind = (post.metadata.interaction ?? selected.metadata.interaction)
    ?.kind;
  const [merges, setMerges] = useState<string[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [editing, setEditing] = useState(false);
  const [withdrawing, setWithdrawing] = useState(false);
  const [reason, setReason] = useState("");
  const pending = useRef(false);
  const retry = useRef({ content: "", key: "" });
  useEffect(() => {
    if (!initiallyOpen) return;
    let active = true;
    setBusy(true);
    void request<History>({
      method: "history",
      id: post.id,
      include_private: true,
      after: null,
    })
      .then((next) => {
        if (active) setHistory(next);
      })
      .catch((error) => {
        if (active) setError(String(error));
      })
      .finally(() => {
        if (active) setBusy(false);
      });
    return () => {
      active = false;
    };
  }, [initiallyOpen, post.id]);
  async function run(work: () => Promise<void>) {
    if (pending.current) return;
    pending.current = true;
    setBusy(true);
    setError("");
    try {
      await work();
    } catch (error) {
      setError(String(error));
    } finally {
      pending.current = false;
      setBusy(false);
    }
  }
  async function load(after: string | null = null) {
    const next = await request<History>({
      method: "history",
      id: post.id,
      include_private: true,
      after,
    });
    setHistory((previous) =>
      after && previous
        ? { ...next, versions: [...previous.versions, ...next.versions] }
        : next,
    );
  }
  async function save() {
    const parents = [...new Set([selected.id, ...merges])].sort();
    const formatted = await prepare(body, options);
    const content = JSON.stringify({ parents, formatted });
    if (retry.current.content !== content)
      retry.current = { content, key: crypto.randomUUID() };
    await request({
      method: "revise",
      parents,
      body: formatted,
      keep_media: true,
      attachments: [],
      idempotency_key: retry.current.key,
    });
    setEditing(false);
    await onSaved();
  }
  return (
    <section className="revision-panel" aria-label="Post versions">
      <Button
        variant="ghost"
        disabled={busy}
        aria-expanded={opened}
        onClick={() => {
          setOpened(!opened);
          if (!opened) void run(() => load());
        }}
      >
        {post.metadata.revision ? "Edited · History" : "History"}
      </Button>
      {opened ? (
        <div className="revision-content">
          {busy ? (
            <p className="small" role="status">
              Working…
            </p>
          ) : null}
          {error ? (
            <p className="small" role="alert">
              {error}
            </p>
          ) : null}
          {history ? (
            <>
              {!kind &&
              (history.heads.length > 1 || history.heads_truncated) ? (
                <p className="small">
                  This post has concurrent versions. Choose which versions to
                  combine in a new edit.
                </p>
              ) : null}
              <ul className="revision-list">
                {history.versions.map((version) => (
                  <li key={version.id}>
                    <Button
                      variant="ghost"
                      disabled={busy}
                      aria-pressed={selected.id === version.id}
                      onClick={() =>
                        void run(async () => {
                          const next = await request<Post>({
                            method: "read_version",
                            id: version.id,
                            include_private: true,
                          });
                          setSelected(next);
                          setBody(strip(next.body));
                          configure(settings(next.body));
                          setMerges([]);
                          setEditing(false);
                        })
                      }
                    >
                      {new Date(version.created_at * 1000).toLocaleString()} ·{" "}
                      {short(version.id)}
                      {history.heads.includes(version.id) ? " · Current" : ""}
                    </Button>
                    {version.status !== "verified" ? (
                      <p className="small">
                        {version.status}: {version.reason}
                      </p>
                    ) : null}
                  </li>
                ))}
              </ul>
              {history.next ? (
                <Button
                  disabled={busy}
                  onClick={() => void run(() => load(history.next))}
                >
                  More versions
                </Button>
              ) : null}
              {selected.id !== post.id ? (
                <Suspense
                  fallback={
                    <pre className="plain-fallback">
                      {strip(questionContent(selected))}
                    </pre>
                  }
                >
                  <Markdown
                    body={questionContent(selected)}
                    attachments={selected.metadata.attachments}
                  />
                </Suspense>
              ) : null}
              {history.withdrawn ? (
                <p className="small">
                  Withdrawn. Content is retained locally and excluded from
                  public discovery and serving.
                </p>
              ) : null}
              {author === post.metadata.author &&
              !readDisplay(post.body).credits &&
              !history.withdrawn ? (
                <>
                  {isProfilePost(post) || isProfilePost(selected) ? (
                    <p className="small">
                      Choose Edit profile on your profile page to make changes.
                    </p>
                  ) : kind ? (
                    <p className="small">
                      {kind === "answer"
                        ? "Open the question to edit your answer."
                        : kind === "poll_report"
                          ? "Open the poll to share an updated report."
                          : "Answers belong to this exact question. Ask a new question to change it."}
                    </p>
                  ) : !editing ? (
                    <Button
                      disabled={
                        busy ||
                        withdrawing ||
                        history.versions.some(
                          (version) =>
                            version.id === selected.id &&
                            version.status !== "verified",
                        )
                      }
                      onClick={() => setEditing(true)}
                    >
                      Edit this version
                    </Button>
                  ) : (
                    <>
                      <label htmlFor={`revision-${post.id}`} className="small">
                        New version
                      </label>
                      <ComposerEditor
                        text={body}
                        onChange={setBody}
                        options={options}
                        configure={configure}
                        files={selected.metadata.attachments}
                        media={{}}
                        disabled={busy}
                        placeholder="New version"
                        source={
                          <Textarea
                            id={`revision-${post.id}`}
                            value={body}
                            onValueChange={setBody}
                            disabled={busy}
                            aria-label="Revised Markdown"
                          />
                        }
                      />
                      {history.heads
                        .filter((id) => id !== selected.id)
                        .map((id) => (
                          <label className="revision-merge" key={id}>
                            <input
                              type="checkbox"
                              checked={merges.includes(id)}
                              disabled={
                                busy ||
                                (merges.length >= 7 && !merges.includes(id))
                              }
                              onChange={(event) =>
                                setMerges((current) =>
                                  event.target.checked
                                    ? [...current, id]
                                    : current.filter((value) => value !== id),
                                )
                              }
                            />
                            Include branch {short(id)}
                          </label>
                        ))}
                      <p className="small muted">
                        Saves a new MDT version and keeps earlier versions.
                        Existing media is retained. Posts on other platforms are
                        unchanged.
                      </p>
                      <Button
                        variant="primary"
                        disabled={
                          busy ||
                          new TextEncoder().encode(body).length > 256 * 1024 ||
                          (!body.trim() &&
                            !selected.metadata.attachments.length)
                        }
                        onClick={() => void run(save)}
                      >
                        Save version
                      </Button>
                      <Button
                        variant="ghost"
                        disabled={busy}
                        onClick={() => setEditing(false)}
                      >
                        Cancel
                      </Button>
                    </>
                  )}
                  {!editing && !withdrawing ? (
                    <Button
                      variant="ghost"
                      disabled={busy}
                      onClick={() => setWithdrawing(true)}
                    >
                      Withdraw post
                    </Button>
                  ) : null}
                  {withdrawing ? (
                    <>
                      <p className="small">
                        Withdraw this post and all its versions from public
                        feeds, search and serving. Local files stay available
                        for your records. This cannot be undone for this post.
                        Other platforms and existing copies are unaffected.
                      </p>
                      <label
                        htmlFor={`withdrawal-${post.id}`}
                        className="small"
                      >
                        Public explanation (optional)
                      </label>
                      <Textarea
                        id={`withdrawal-${post.id}`}
                        value={reason}
                        onValueChange={setReason}
                        disabled={busy}
                        aria-label="Withdrawal explanation"
                      />
                      <Button
                        variant="primary"
                        disabled={
                          busy || new TextEncoder().encode(reason).length > 4096
                        }
                        onClick={() =>
                          void run(async () => {
                            await request({
                              method: "withdraw",
                              id: post.id,
                              reason,
                            });
                            setWithdrawing(false);
                            await load();
                            await onSaved();
                          })
                        }
                      >
                        Confirm withdrawal
                      </Button>
                      <Button
                        variant="ghost"
                        disabled={busy}
                        onClick={() => setWithdrawing(false)}
                      >
                        Cancel
                      </Button>
                    </>
                  ) : null}
                </>
              ) : null}
            </>
          ) : null}
        </div>
      ) : null}
    </section>
  );
}
