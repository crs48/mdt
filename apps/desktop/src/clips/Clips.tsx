import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { save } from "@tauri-apps/plugin-dialog";
import { Video, Bookmark, Scissors, PhoneOff } from "lucide-react";
import { z } from "zod";
import { capture } from "./capture";
import { connect, sendPreview } from "./peer";
import "./clips.css";

const cut = z.object({
  start: z.number().int().nonnegative(),
  end: z.number().int().positive(),
  caption: z.string().max(500),
  destination: z.string().max(200),
});
const revision = z.number().int().nonnegative();
const session = z.object({
  phase: z.enum(["live", "request", "recording", "saving", "review"]),
  duration: z.number().nonnegative(),
  marks: z.array(z.number().nonnegative()),
  cut,
  revision,
  ready: z.boolean(),
  approved: z.boolean(),
  guestApproved: z.boolean(),
  private: z.boolean(),
});
type Session = z.infer<typeof session>;
const action = z.discriminatedUnion("type", [
  z.object({ type: z.literal("consent"), revision }),
  z.object({ type: z.literal("decline") }),
  z.object({ type: z.literal("mark") }),
  z.object({ type: z.literal("stop") }),
  z.object({ type: z.literal("edit"), revision, cut }),
  z.object({ type: z.literal("approve"), revision }),
  z.object({ type: z.literal("private"), revision }),
]);
type Action = z.infer<typeof action>;
const initial: Session = {
  phase: "live",
  duration: 0,
  marks: [],
  cut: { start: 0, end: 1, caption: "", destination: "" },
  revision: 0,
  ready: false,
  approved: false,
  guestApproved: false,
  private: false,
};
function timestamp(ms: number) {
  return (
    Math.floor(ms / 60000) +
    ":" +
    String(Math.floor(ms / 1000) % 60).padStart(2, "0")
  );
}
function Review({
  state,
  host,
  url,
  send,
  render,
  busy,
  download,
}: {
  state: Session;
  host: boolean;
  url: string;
  send: (a: Action) => void;
  render: () => void;
  busy: boolean;
  download: () => void;
}) {
  const { revision, approved, guestApproved, marks, duration } = state;
  const [draft, setDraft] = useState(state.cut);
  const dirty = JSON.stringify(draft) !== JSON.stringify(state.cut);
  const length = draft.end - draft.start;
  const valid = length > 0 && length <= 120000;
  const ready = state.ready && !!url && !dirty;
  return (
    <div className="clip-review">
      <h3>
        <Scissors size={16} /> Review together · {timestamp(duration)} recorded
      </h3>
      <div className="clip-controls">
        {marks.map((ms, i) => (
          <button
            key={i}
            onClick={() =>
              setDraft({
                ...draft,
                start: Math.max(0, ms - 30000),
                end: Math.min(ms + 2000, duration),
              })
            }
          >
            Bookmark · {timestamp(ms)}
          </button>
        ))}
      </div>
      <div className="clip-controls">
        {(["start", "end"] as const).map((field) => (
          <label key={field}>
            {field === "start" ? "Start" : "End"} (seconds)
            <input
              type="number"
              step=".1"
              min={0}
              max={duration / 1000}
              value={draft[field] / 1000}
              onChange={(e) =>
                setDraft({
                  ...draft,
                  [field]: Math.min(
                    duration,
                    Math.max(0, Math.round(Number(e.target.value) * 1000)),
                  ),
                })
              }
            />
          </label>
        ))}
        <span>
          {valid ? (length / 1000).toFixed(1) + "s" : "Choose 0–120 seconds"}
        </span>
      </div>
      <label>
        Caption and credits
        <input
          maxLength={500}
          placeholder="What did we discover together?"
          value={draft.caption}
          onChange={(e) => setDraft({ ...draft, caption: e.target.value })}
        />
      </label>
      <label>
        Account and audience
        <input
          maxLength={200}
          placeholder="e.g. Chris’s YouTube · public"
          value={draft.destination}
          onChange={(e) => setDraft({ ...draft, destination: e.target.value })}
        />
      </label>
      {dirty ? (
        <button
          disabled={!valid || busy}
          onClick={() => send({ type: "edit", cut: draft, revision })}
        >
          Apply changes and reset approvals
        </button>
      ) : host && !ready ? (
        <button disabled={busy} onClick={render}>
          {busy ? "Preparing preview…" : "Share preview with guest"}
        </button>
      ) : null}
      {ready ? (
        <>
          <video src={url} controls playsInline />
          <p>
            {state.private
              ? "Kept private"
              : Number(approved) +
                Number(guestApproved) +
                " of 2 approved"}{" "}
            · Version {revision}
          </p>
          <div className="clip-controls">
            <button
              className="clip-primary"
              disabled={
                state.private ||
                !draft.destination.trim() ||
                (host ? approved : guestApproved)
              }
              onClick={() => send({ type: "approve", revision })}
            >
              Approve this version
            </button>
            <button
              disabled={state.private}
              onClick={() => send({ type: "private", revision })}
            >
              Keep private
            </button>
            {host && approved && guestApproved && (
              <button onClick={download}>Export MP4</button>
            )}
          </div>
        </>
      ) : !host && !dirty ? (
        <p>Waiting for the host to share a preview.</p>
      ) : null}
    </div>
  );
}

function Recordings() {
  const [items, setItems] = useState<[string, number][]>([]);
  const [confirm, setConfirm] = useState("");
  const [error, setError] = useState("");
  useEffect(() => {
    invoke<[string, number][]>("clip_list")
      .then(setItems)
      .catch((e) => setError(String(e)));
  }, []);
  return (
    <>
      {error && <p role="alert">{error}</p>}
      {!!items.length && (
        <details>
          <summary>On this device · {items.length} private recordings</summary>
          <p>
            Deleting removes the original and previews. Exported files stay
            where you saved them.
          </p>
          {items.map(([id, time]) => (
            <div key={id} className="clip-controls">
              <span>{new Date(time * 1000).toLocaleString()}</span>
              {confirm === id ? (
                <>
                  <button
                    onClick={async () => {
                      try {
                        await invoke("clip_delete", { id });
                        setItems((old) => old.filter(([key]) => key !== id));
                        setConfirm("");
                      } catch (e) {
                        setError(String(e));
                      }
                    }}
                  >
                    Delete permanently
                  </button>
                  <button onClick={() => setConfirm("")}>Cancel</button>
                </>
              ) : (
                <button onClick={() => setConfirm(id)}>Delete recording</button>
              )}
            </div>
          ))}
        </details>
      )}
    </>
  );
}

export default function Clips({
  token,
  onActive,
}: {
  token?: string;
  onActive?: (active: boolean) => void;
}) {
  const host = token === undefined;
  const [state, update] = useState(initial);
  const current = useRef(initial);
  const [status, setStatus] = useState("");
  const [invite, setInvite] = useState("");
  const [connected, setConnected] = useState(false);
  const [active, setActive] = useState(false);
  const [busy, setBusy] = useState(false);
  const [url, setUrl] = useState("");
  const [muted, setMuted] = useState(false);
  const control = useRef<AbortController | null>(null);
  const channel = useRef<RTCDataChannel | null>(null);
  const local = useRef<HTMLVideoElement>(null);
  const remote = useRef<HTMLVideoElement>(null);
  const recorder = useRef<ReturnType<typeof capture> | null>(null);
  const project = useRef("");
  const { phase, revision } = state;
  useEffect(
    () => () => {
      end("");
    },
    [],
  );
  useEffect(
    () => () => {
      if (url) URL.revokeObjectURL(url);
    },
    [url],
  );

  function sync(patch: Partial<Session>) {
    const next = { ...current.current, ...patch };
    current.current = next;
    update(next);
    if (host && channel.current?.readyState === "open")
      channel.current.send(JSON.stringify(next));
  }
  function end(message: string) {
    const controller = control.current;
    if (!controller) return;
    control.current = null;
    controller.abort();
    channel.current = null;
    for (const element of [local.current, remote.current]) {
      if (element?.srcObject instanceof MediaStream) {
        element.srcObject.getTracks().forEach((t) => t.stop());
        element.srcObject = null;
      }
    }
    void recorder.current?.stop().catch(() => {});
    recorder.current = null;
    setUrl("");
    setInvite("");
    setConnected(false);
    setActive(false);
    setBusy(false);
    onActive?.(false);
    sync(initial);
    setStatus(message);
  }
  async function stop() {
    const recording = recorder.current;
    if (!recording) return;
    recorder.current = null;
    const duration = recording.elapsed();
    const controller = control.current;
    sync({ phase: "saving" });
    try {
      await recording.stop();
      if (controller !== control.current) return;
      const end = Math.min(
        duration,
        (current.current.marks[0] ?? duration) + 2000,
      );
      sync({
        phase: "review",
        duration,
        cut: { ...initial.cut, start: Math.max(0, end - 30000), end },
      });
    } catch (error) {
      if (controller === control.current) end(String(error));
    }
  }
  function send(event: Action) {
    if (!host) {
      channel.current?.send(JSON.stringify(event));
      return;
    }
    handle(event, true);
  }
  function handle(event: Action, fromHost = false) {
    const s = current.current;
    if ("revision" in event && s.revision !== event.revision) return;
    if (s.phase === "request") {
      if (event.type === "decline") sync({ phase: "live" });
      if (event.type === "consent" && !fromHost) {
        try {
          project.current = crypto.randomUUID().replaceAll("-", "");
          recorder.current = capture(
            project.current,
            [local.current!, remote.current!],
            end,
          );
          sync({ phase: "recording" });
        } catch (error) {
          sync({ phase: "live" });
          setStatus(String(error));
        }
      }
    } else if (s.phase === "recording") {
      if (event.type === "mark" && recorder.current && s.marks.length < 200)
        sync({ marks: [...s.marks, recorder.current.elapsed()] });
      if (event.type === "stop") void stop();
    } else if (s.phase === "review") {
      if (event.type === "edit") {
        const { start, end } = event.cut;
        if (start >= end || end > s.duration || end - start > 120000) return;
        setUrl("");
        sync({
          cut: event.cut,
          revision: s.revision + 1,
          ready: false,
          approved: false,
          guestApproved: false,
          private: false,
        });
      }
      if (event.type === "private")
        sync({ private: true, approved: false, guestApproved: false });
      if (
        event.type === "approve" &&
        s.ready &&
        !s.private &&
        s.cut.destination.trim()
      )
        sync(fromHost ? { approved: true } : { guestApproved: true });
    }
  }
  function attach(peer: RTCDataChannel) {
    channel.current = peer;
    setInvite("");
    setConnected(true);
    setStatus("");
    const chunks: ArrayBuffer[] = [];
    let remaining = 0,
      version = -1;
    peer.onmessage = ({ data }) => {
      try {
        if (data instanceof ArrayBuffer) {
          if (host || !data.byteLength || data.byteLength > remaining)
            throw Error("Unexpected media");
          remaining -= data.byteLength;
          chunks.push(data);
          if (!remaining && version === current.current.revision)
            setUrl(
              URL.createObjectURL(new Blob(chunks, { type: "video/mp4" })),
            );
          return;
        }
        const message = JSON.parse(data);
        if (host) handle(action.parse(message));
        else if (message.type === "preview") {
          chunks.length = 0;
          version = message.revision;
          remaining = z
            .number()
            .int()
            .positive()
            .max(40 * 1024 * 1024)
            .parse(message.size);
        } else {
          const next = session.parse(message);
          if (next.revision !== current.current.revision) setUrl("");
          sync(next);
        }
      } catch {
        end("Invalid call message");
      }
    };
  }
  async function join() {
    const controller = new AbortController();
    control.current = controller;
    setActive(true);
    onActive?.(true);
    setMuted(false);
    setStatus("Connecting…");
    try {
      const stream = await navigator.mediaDevices.getUserMedia({
        audio: true,
        video: true,
      });
      if (controller.signal.aborted) {
        stream.getTracks().forEach((t) => t.stop());
        return;
      }
      local.current!.srcObject = stream;
      await connect(stream, token, controller.signal, {
        invite: (link) => {
          setInvite(link);
          setStatus("Waiting for your guest");
        },
        remote: (stream) => {
          remote.current!.srcObject = stream;
        },
        connected: attach,
        ended: end,
      });
    } catch (error) {
      if (!controller.signal.aborted) end(String(error));
    }
  }
  async function render() {
    const peer = channel.current!;
    setBusy(true);
    setStatus("");
    try {
      const data = await invoke<ArrayBuffer>("clip_render", {
        id: project.current,
        ...state.cut,
        revision,
      });
      if (channel.current !== peer || current.current.revision !== revision)
        return;
      await sendPreview(peer, revision, data);
      if (channel.current !== peer || current.current.revision !== revision)
        return;
      setUrl(URL.createObjectURL(new Blob([data], { type: "video/mp4" })));
      sync({ ready: true });
    } catch (error) {
      if (channel.current === peer) setStatus(String(error));
    } finally {
      if (channel.current === peer) setBusy(false);
    }
  }
  async function download() {
    try {
      const path = await save({
        defaultPath: "mdt-clip.mp4",
        filters: [{ name: "Video", extensions: ["mp4"] }],
      });
      const s = current.current;
      if (path && s === state && s.approved && s.guestApproved) {
        await invoke("clip_export", { path, id: project.current, revision });
        setStatus("Saved MP4");
      }
    } catch (error) {
      setStatus(String(error));
    }
  }
  return (
    <section className="clips">
      {!active && (
        <>
          <Video size={28} />
          <h2>{host ? "Start a private call" : "Join a private MDT call"}</h2>
          <p>
            {host
              ? "Invite one friend by link. Either of you can bookmark a moment and help trim the clip."
              : "You’ll share your camera and microphone with the host."}{" "}
            Recording requires both people’s consent. The host keeps the source
            locally. Review and approve exports together before hanging up.
          </p>
          <button className="clip-primary" onClick={join}>
            {host ? "Host a call" : "Join call"}
          </button>
          {host && <Recordings />}
        </>
      )}
      <div role="status">{status}</div>
      {invite && (
        <div className="clip-controls">
          <input
            aria-label="Private call link"
            readOnly
            value={invite}
            onFocus={(e) => e.target.select()}
          />
          <button
            onClick={() =>
              navigator.clipboard.writeText(invite).then(
                () => setStatus("Copied · share privately with one friend"),
                () => setStatus("Select and copy the link manually"),
              )
            }
          >
            Copy invite
          </button>
        </div>
      )}
      <div className="clip-videos" hidden={!active}>
        <video ref={local} autoPlay muted playsInline />
        <video ref={remote} autoPlay playsInline hidden={!connected} />
      </div>
      {active && (
        <div className="clip-controls">
          {connected && (
            <button
              onClick={() => {
                (local.current!.srcObject as MediaStream)
                  .getAudioTracks()
                  .forEach((t) => (t.enabled = muted));
                setMuted(!muted);
              }}
            >
              {muted ? "Unmute" : "Mute"}
            </button>
          )}
          {connected && host && phase === "live" && (
            <button
              onClick={() => sync({ phase: "request", revision: revision + 1 })}
            >
              Request recording
            </button>
          )}
          {phase === "request" && (
            <>
              <span>
                {host
                  ? "Waiting for consent…"
                  : "Allow the host to save both voices and cameras locally?"}
              </span>
              {!host && (
                <button onClick={() => send({ type: "consent", revision })}>
                  Allow recording
                </button>
              )}
              <button onClick={() => send({ type: "decline" })}>
                {host ? "Cancel request" : "Keep off record"}
              </button>
            </>
          )}
          {phase === "recording" && (
            <>
              <strong>● Recording</strong>
              <button onClick={() => send({ type: "mark" })}>
                <Bookmark size={15} /> Save that bit · {state.marks.length}
              </button>
              <button onClick={() => send({ type: "stop" })}>
                Stop recording
              </button>
            </>
          )}
          {phase === "saving" && <span>Saving recording…</span>}
          <button onClick={() => end("Call ended")}>
            <PhoneOff size={15} /> End call
          </button>
        </div>
      )}
      {phase === "review" && (
        <Review
          key={revision}
          state={state}
          host={host}
          url={url}
          send={send}
          render={render}
          busy={busy}
          download={download}
        />
      )}
    </section>
  );
}
