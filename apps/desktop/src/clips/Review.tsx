import { useEffect, useRef, useState, type PointerEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  Bookmark,
  Check,
  Download,
  Lock,
  Play,
  Scissors,
  Send,
  Sparkles,
  Undo2,
} from "lucide-react";
import type { Action, Session } from "./Clips";
import "./review.css";

type Span = { start: number; end: number };
type Edge = keyof Span;
const limit = 120_000;
const clamp = (n: number, min: number, max: number) =>
  Math.max(min, Math.min(n, max));
const time = (ms: number) =>
  Math.floor(ms / 60_000) +
  ":" +
  String(Math.floor(ms / 1000) % 60).padStart(2, "0");
const seconds = (ms: number) => Number((ms / 1000).toFixed(1)) + "s";

function Timeline({
  span,
  duration,
  marks,
  change,
  cursor,
}: {
  span: Span;
  duration: number;
  marks: number[];
  change: (range: Span) => void;
  cursor?: number;
}) {
  const drag = useRef<{
    id: number;
    edge: Edge | "both";
    origin: number;
    range: Span;
  } | null>(null);
  const { start, end } = span;
  const length = end - start;
  const percent = (ms: number) => (100 * ms) / Math.max(duration, 1) + "%";
  function adjust(edge: Edge, ms: number, range = span) {
    change(
      edge === "start"
        ? { start: clamp(ms, 0, range.end - 1), end: range.end }
        : { start: range.start, end: clamp(ms, range.start + 1, duration) },
    );
  }
  function position(event: PointerEvent<HTMLDivElement>) {
    const bounds = event.currentTarget.getBoundingClientRect();
    return Math.round(
      ((event.clientX - bounds.left) / bounds.width) * duration,
    );
  }
  function pointerDown(e: PointerEvent<HTMLDivElement>) {
    if (e.button !== 0 || drag.current) return;
    const x = position(e);
    const edge = (e.target as HTMLElement).closest<HTMLElement>("[data-edge]")
      ?.dataset.edge as Edge | "both" | undefined;
    const target = edge ?? (x < (start + end) / 2 ? "start" : "end");
    e.currentTarget.setPointerCapture(e.pointerId);
    drag.current = {
      id: e.pointerId,
      edge: target,
      origin: edge || target === "both" ? x : span[target],
      range: { start, end },
    };
    if (!edge && target !== "both") adjust(target, x);
  }
  function move(e: PointerEvent<HTMLDivElement>) {
    const d = drag.current;
    if (!d || d.id !== e.pointerId) return;
    const delta = position(e) - d.origin;
    if (d.edge === "both") {
      const next = clamp(d.range.start + delta, 0, duration - length);
      change({ start: next, end: next + length });
    } else adjust(d.edge, d.range[d.edge] + delta, d.range);
  }
  const step =
    [
      100, 250, 500, 1000, 2000, 5000, 10000, 15000, 30000, 60000, 120000,
      300000, 600000, 1800000, 3600000,
    ].find((t) => t * 7 >= duration) ?? Math.ceil(duration / 6);
  return (
    <div className="trim-strip">
      <div className="trim-labels" aria-hidden="true">
        {Array.from(
          { length: Math.max(1, Math.ceil((0.92 * duration) / step)) },
          (_, i) => (
            <span key={i} style={{ left: percent(i * step) }}>
              {duration < 60000 ? (i * step) / 1000 + "s" : time(i * step)}
            </span>
          ),
        )}
      </div>
      <div className="trim-ruler" aria-hidden="true">
        {Array.from({ length: Math.ceil((duration * 5) / step) }, (_, i) => (
          <span
            key={i}
            style={{
              left: percent((i * step) / 5),
              height: i % 5 === 0 ? 10 : 5,
            }}
          />
        ))}
      </div>
      <div className="trim-pins">
        {marks.map((ms, i) => (
          <button
            key={i}
            style={{ left: percent(ms) }}
            title={"Select bookmark at " + time(ms)}
            aria-label={"Bookmark " + (i + 1) + " at " + time(ms)}
            onClick={() =>
              change({
                start: Math.max(0, ms - 30000),
                end: Math.min(ms + 2000, duration),
              })
            }
          >
            <Bookmark size={14} fill="currentColor" />
          </button>
        ))}
      </div>
      <div
        className="trim-track"
        onPointerDown={pointerDown}
        onPointerMove={move}
        onLostPointerCapture={() => (drag.current = null)}
      >
        <div
          className="trim-region"
          data-edge="both"
          style={{ left: percent(start), width: percent(length) }}
        >
          {length / duration > 0.33 && <span>{seconds(length)}</span>}
        </div>
        {(["start", "end"] as const).map((edge) => (
          <div
            key={edge}
            data-edge={edge}
            role="slider"
            tabIndex={0}
            aria-label={edge === "start" ? "Trim start" : "Trim end"}
            aria-valuemin={edge === "start" ? 0 : start + 1}
            aria-valuemax={edge === "start" ? end - 1 : duration}
            aria-valuenow={span[edge]}
            aria-valuetext={seconds(span[edge])}
            className={"trim-grip trim-" + edge}
            style={{ left: percent(span[edge]) }}
            onKeyDown={(e) => {
              const step = e.shiftKey ? 1000 : 100;
              const next: Record<string, number> = {
                ArrowRight: span[edge] + step,
                ArrowUp: span[edge] + step,
                ArrowLeft: span[edge] - step,
                ArrowDown: span[edge] - step,
                Home: 0,
                End: duration,
              };
              if (Object.hasOwn(next, e.key)) {
                e.preventDefault();
                adjust(edge, next[e.key]);
              }
            }}
          />
        ))}
        {cursor !== undefined && (
          <div
            className="trim-cursor"
            style={{ left: percent(clamp(cursor, start, end)) }}
          />
        )}
      </div>
      <div className="trim-tools">
        {(["start", "end"] as const).map((edge) => (
          <label key={edge}>
            {edge === "start" ? "In" : "Out"}
            <input
              aria-label={
                edge === "start" ? "Start (seconds)" : "End (seconds)"
              }
              type="number"
              step=".001"
              min={0}
              max={duration / 1000}
              value={span[edge] / 1000}
              onChange={(e) =>
                adjust(edge, Math.round(Number(e.target.value) * 1000))
              }
            />
            s
          </label>
        ))}
        <span>
          {length > limit
            ? "Trim to 120s or less"
            : seconds(length) + " selected"}
        </span>
      </div>
    </div>
  );
}

export default function Review({
  state,
  host,
  url,
  send,
  render,
  busy,
  download,
  suggestions = [],
  projectId,
}: {
  state: Session;
  host: boolean;
  url: string;
  send: (a: Action) => void;
  render: () => void;
  busy: boolean;
  download: () => void;
  suggestions?: (Span & { title: string })[];
  projectId?: string;
}) {
  const { revision, approved, guestApproved, marks, duration } = state;
  const [draft, setDraft] = useState(state.cut);
  const [cursor, setCursor] = useState<number>();
  const [checking, setChecking] = useState(false);
  const [problem, setProblem] = useState("");
  const [local, setLocal] = useState<{ range: Span; data: ArrayBuffer }>();
  const [src, setSrc] = useState("");
  useEffect(() => {
    if (!local) return;
    const blob = URL.createObjectURL(
      new Blob([local.data], { type: "video/mp4" }),
    );
    setSrc(blob);
    return () => URL.revokeObjectURL(blob);
  }, [local]);
  const { start, end } = draft;
  const dirty = JSON.stringify(draft) !== JSON.stringify(state.cut);
  const length = end - start;
  const valid = length > 0 && length <= limit;
  const ready = state.ready && !!url && !dirty;
  const preview = ready
    ? url
    : local?.range.start === start && local.range.end === end
      ? src
      : "";
  const count = Number(approved) + Number(guestApproved);
  const mine = host ? approved : guestApproved;
  const blocked = busy || checking;
  async function audition() {
    setProblem("");
    setChecking(true);
    try {
      // The scratch render is outside the sequence of shared revision files.
      const data = await invoke<ArrayBuffer>("clip_render", {
        id: projectId,
        start,
        end,
        revision: 0xffffffff,
      });
      setLocal({ range: { start, end }, data });
    } catch (e) {
      setProblem(String(e));
    } finally {
      setChecking(false);
    }
  }
  const select = (span: Span) => {
    setDraft((d) => ({ ...d, start: span.start, end: span.end }));
    setCursor(undefined);
    setProblem("");
  };
  return (
    <section className="cut-desk" aria-label="Review together">
      <div className="cut-title">
        <Scissors size={16} /> Review together <small>v{revision}</small>
        <span aria-live="polite">
          {dirty
            ? "Unsaved changes"
            : state.private
              ? "Kept private"
              : ready
                ? count + " of 2 approved"
                : seconds(duration) + " recorded"}
        </span>
      </div>
      {!!suggestions.length && (
        <div className="cut-suggestions">
          {suggestions.map((s, i) => (
            <button
              key={i}
              onClick={() => select(s)}
              disabled={s.start < 0 || s.end > duration || s.end <= s.start}
            >
              <Sparkles size={13} />
              {s.title} · {seconds(s.end - s.start)}
            </button>
          ))}
        </div>
      )}
      <Timeline
        span={draft}
        duration={duration}
        marks={marks}
        change={select}
        cursor={preview ? cursor : undefined}
      />
      <div className="cut-fields">
        {preview && (
          <div className="cut-player">
            <video
              src={preview}
              playsInline
              controls
              onTimeUpdate={(e) =>
                setCursor(start + 1000 * e.currentTarget.currentTime)
              }
            />
            <span>{ready ? "Shared" : "Only you"}</span>
          </div>
        )}
        <div className="cut-details">
          <label>
            Caption and credits
            <textarea
              rows={2}
              placeholder="What did we discover together?"
              maxLength={500}
              value={draft.caption}
              onChange={(e) => setDraft({ ...draft, caption: e.target.value })}
            />
          </label>
          <label>
            Account and audience
            <input
              placeholder="e.g. Mira’s YouTube · public"
              maxLength={200}
              value={draft.destination}
              onChange={(e) =>
                setDraft({ ...draft, destination: e.target.value })
              }
            />
          </label>
          {ready && (
            <div className="cut-people">
              {[approved, guestApproved].map((ok, i) => (
                <span key={i} data-ok={ok}>
                  <Check size={12} />
                  {i ? "Guest" : "Host"}
                  {(i === 0) === host ? " (you)" : ""}
                </span>
              ))}
            </div>
          )}
        </div>
      </div>
      {problem && <div role="alert">{problem}</div>}
      <div className="cut-buttons">
        {host && projectId && !preview && (
          <button onClick={audition} disabled={!valid || blocked}>
            <Play size={14} />
            {checking ? "Rendering…" : "Preview privately"}
          </button>
        )}
        {dirty ? (
          <>
            <button
              onClick={() => {
                setDraft(state.cut);
                setCursor(undefined);
              }}
            >
              <Undo2 size={14} />
              Revert
            </button>
            <button
              className="cut-action"
              disabled={!valid || blocked}
              onClick={() => send({ type: "edit", cut: draft, revision })}
            >
              {count ? "Apply changes and reset approvals" : "Apply changes"}
            </button>
          </>
        ) : !ready ? (
          host ? (
            <button
              className="cut-action"
              onClick={render}
              disabled={blocked || !valid}
            >
              <Send size={14} />
              {busy ? "Preparing preview…" : "Share preview with guest"}
            </button>
          ) : (
            <span>Waiting for the host to share a preview.</span>
          )
        ) : (
          <>
            <button
              disabled={state.private}
              onClick={() => send({ type: "private", revision })}
            >
              <Lock size={14} />
              Keep private
            </button>
            {!state.private && !draft.destination.trim() && (
              <span>Add an audience before approving.</span>
            )}
            {!state.private && !mine && (
              <button
                className="cut-action"
                disabled={!draft.destination.trim()}
                onClick={() => send({ type: "approve", revision })}
              >
                <Check size={15} />
                Approve this version
              </button>
            )}
            {host && !state.private && count === 2 && (
              <button className="cut-action" onClick={download}>
                <Download size={14} />
                Export MP4
              </button>
            )}
          </>
        )}
      </div>
    </section>
  );
}
