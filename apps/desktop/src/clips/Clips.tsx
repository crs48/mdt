import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { save } from "@tauri-apps/plugin-dialog";
import { Horizon } from "./Horizon";
import Review from "./Review";
import { Expiry, Timer, Devices, Meter, Journal, timeLabel } from "./RoomTools";
import { checkCaptions, startCaptions, type Caption } from "./captions";
import { analyzeTranscript, type Analysis } from "./notes";
import {
  Columns2,
  PictureInPicture2,
  Scan,
  Eye,
  EyeOff,
  Mic,
  MicOff,
  VideoOff,
  Video,
  Bookmark,
  Phone,
  LockKeyhole,
  ArrowUpRight,
  Copy,
  Check,
  Captions,
  Circle,
  Square,
  Headphones,
  X,
  Maximize2,
  Minimize2,
  AudioLines,
  Link2,
  LoaderCircle,
  ChevronRight,
} from "lucide-react";
import { z } from "zod";
import { capture } from "./capture";
import { connect, sendPreview } from "./peer";
import "./clips.css";
import "./live.css";

const cut = z.object({
  start: z.number().int().nonnegative(),
  end: z.number().int().positive(),
  caption: z.string().max(500),
  destination: z.string().max(200),
});
const revision = z.number().int().nonnegative();
const session = z.object({
  captions: z.boolean(),
  processor: z.enum(["", "local", "claude", "codex"]),
  requestId: z.string(),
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
export type Session = z.infer<typeof session>;
const action = z.discriminatedUnion("type", [
  z.object({ type: z.literal("answer"), id: z.string(), allow: z.boolean() }),
  z.object({ type: z.literal("consent"), revision }),
  z.object({ type: z.literal("decline") }),
  z.object({ type: z.literal("mark") }),
  z.object({ type: z.literal("stop") }),
  z.object({ type: z.literal("edit"), revision, cut }),
  z.object({ type: z.literal("approve"), revision }),
  z.object({ type: z.literal("private"), revision }),
]);
export type Action = z.infer<typeof action>;
const initial: Session = {
  captions: false,
  processor: "",
  requestId: "",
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
  initialName = "",
  dismiss,
  onActive,
  renderInvite,
}: {
  token?: string;
  initialName?: string;
  dismiss?: () => void;
  onActive?: (active: string) => void;
  renderInvite?: (link: string, expires: number) => React.ReactNode;
}) {
  const host = token === undefined;
  const [state, update] = useState(initial);
  const current = useRef(initial);
  const [status, setStatus] = useState("");
  const [invite, setInvite] = useState("");
  const [reveal, showLink] = useState(false);
  const [saved, setSaved] = useState(false);
  useEffect(() => {
    if (!state.marks.length || state.phase !== "recording") {
      setSaved(false);
      return;
    }
    setSaved(true);
    const timeout = setTimeout(() => setSaved(false), 1800);
    return () => clearTimeout(timeout);
  }, [state.marks.length, state.phase]);
  const [corner, setCorner] = useState("");
  const drag = useRef<{ x: number; y: number } | null>(null);
  const moveSelf = (e: React.PointerEvent<HTMLButtonElement>) => {
    if (!drag.current || !e.isPrimary) return;
    const el = e.currentTarget.parentElement!;
    const bounds = el.parentElement!.getBoundingClientRect();
    const x = Math.max(
      8,
      Math.min(
        bounds.width - el.offsetWidth - 8,
        e.clientX - bounds.left - drag.current.x,
      ),
    );
    const y = Math.max(
      8,
      Math.min(
        bounds.height - el.offsetHeight - 8,
        e.clientY - bounds.top - drag.current.y,
      ),
    );
    el.style.left = x + "px";
    el.style.top = y + "px";
  };
  function dropSelf(e: React.PointerEvent<HTMLButtonElement>) {
    if (!drag.current) return;
    const el = e.currentTarget.parentElement!;
    const parent = el.parentElement!;
    if (e.type === "pointerup") {
      const left = el.offsetLeft + el.offsetWidth / 2 < parent.clientWidth / 2;
      const top = el.offsetTop + el.offsetHeight / 2 < parent.clientHeight / 2;
      setCorner((top ? "top" : "bottom") + (left ? "-left" : "-right"));
    }
    drag.current = null;
    el.style.left = "";
    el.style.top = "";
  }
  const [hideSelf, setHideSelf] = useState(false);
  const [split, setSplit] = useState(false);
  const [fit, setFit] = useState(false);
  const expires = useRef(0);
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
  const [stream, setStream] = useState<MediaStream | null>(null);
  const [other, setOther] = useState<MediaStream | null>(null);
  const [camera, setCamera] = useState(true);
  const [preview, setPreview] = useState(false);
  const [focus, setFocus] = useState(false);
  useEffect(() => {
    if (!focus) return;
    const exit = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        setFocus(false);
      }
    };
    window.addEventListener("keydown", exit, true);
    return () => window.removeEventListener("keydown", exit, true);
  }, [focus]);
  const [copied, setCopied] = useState(false);
  const [checking, setChecking] = useState(false);
  const [journal, openJournal] = useState(false);
  const [lines, setLines] = useState<Caption[]>([]);
  const transcript = useRef<Caption[]>([]);
  const cc = useRef<ReturnType<typeof startCaptions> | null>(null);
  const [analysis, setAnalysis] = useState<Analysis>();
  const [working, setWorking] = useState(false);
  const [peerInfo, setPeerInfo] = useState({
    name: "",
    camera: true,
    muted: false,
  });
  const [name, setName] = useState(initialName.slice(0, 40));
  const self = useRef({ name: "", camera: true, muted: false });
  function announce() {
    if (channel.current?.readyState === "open")
      channel.current.send(
        JSON.stringify({ type: "presence", ...self.current }),
      );
  }
  async function captions() {
    if (current.current.captions) {
      sync({ captions: false });
      return;
    }
    const active = control.current;
    setChecking(true);
    try {
      await checkCaptions();
      if (active === control.current && current.current.phase === "live")
        sync({ captions: true });
    } catch (e) {
      if (active === control.current) setStatus(String(e));
    } finally {
      setChecking(false);
    }
  }
  async function analyze(provider: "codex" | "claude" | "local") {
    const controller = control.current;
    setWorking(true);
    try {
      const result = await analyzeTranscript(
        provider,
        transcript.current,
        true,
      );
      if (controller === control.current) setAnalysis(result);
    } catch (e) {
      if (controller === control.current) setStatus(String(e));
    } finally {
      if (controller === control.current) setWorking(false);
    }
  }
  function toggle(video: boolean) {
    if (!stream) return;
    const tracks = video ? stream.getVideoTracks() : stream.getAudioTracks();
    tracks.forEach((t) => (t.enabled = video ? !camera : muted));
    if (video) {
      setCamera(!camera);
      self.current.camera = !camera;
    } else {
      setMuted(!muted);
      self.current.muted = !muted;
    }
    announce();
  }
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
    void cc.current?.stop().catch(() => {});
    cc.current = null;
    transcript.current = [];
    setLines([]);
    setAnalysis(undefined);
    setWorking(false);
    openJournal(false);
    setCopied(false);
    setStream(null);
    setOther(null);
    setCamera(true);
    setPreview(false);
    setFocus(false);
    setPeerInfo({ name: "", camera: true, muted: false });
    self.current = { name: "", camera: true, muted: false };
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
    setCorner("");
    setHideSelf(false);
    setSplit(false);
    setConnected(false);
    showLink(false);
    setActive(false);
    setBusy(false);
    onActive?.("");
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
    onActive?.("In call");
    try {
      const listener = cc.current;
      cc.current = null;
      await Promise.all([
        recording.stop(),
        listener?.stop().catch((e) => {
          if (controller === control.current) setStatus(String(e));
        }),
      ]);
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
          onActive?.("Recording");
          if (s.captions) {
            const controller = control.current;
            try {
              cc.current = startCaptions(
                [
                  local.current!.srcObject as MediaStream,
                  remote.current!.srcObject as MediaStream,
                ],
                (line) => {
                  if (controller !== control.current) return;
                  transcript.current = [...transcript.current, line].sort(
                    (a, b) => a.start - b.start,
                  );
                  setLines(transcript.current);
                },
                (error) => {
                  if (controller === control.current) setStatus(error);
                },
              );
              openJournal(true);
            } catch (e) {
              sync({ captions: false });
              setStatus(String(e));
            }
          }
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
      if (
        event.type === "answer" &&
        !fromHost &&
        s.processor &&
        event.id === s.requestId
      ) {
        sync({ processor: "", requestId: "" });
        if (event.allow) void analyze(s.processor);
        else setStatus("Analysis declined. Your transcript stays here.");
      }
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
    announce();
    setInvite("");
    setConnected(true);
    onActive?.("In call");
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
        if (message.type === "presence") {
          setPeerInfo(
            z
              .object({
                name: z.string().max(40),
                camera: z.boolean(),
                muted: z.boolean(),
              })
              .parse(message),
          );
          return;
        }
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
    onActive?.("Preview");
    setMuted(false);
    setStatus("Opening camera and microphone…");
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
      setStream(stream);
      setPreview(true);
      setStatus("");
    } catch (e) {
      if (!controller.signal.aborted)
        end("Check camera and microphone access. " + String(e));
    }
  }
  async function start() {
    const controller = control.current;
    if (!controller || !stream) return;
    setPreview(false);
    setStatus("Connecting…");
    onActive?.("Connecting");
    expires.current = Date.now() + 180000;
    self.current.name = name.trim();
    try {
      await connect(stream, token, controller.signal, {
        invite: (link) => {
          setInvite(link);
          onActive?.("Waiting");
          setStatus("");
        },
        remote: (stream) => {
          if (controller.signal.aborted) return;
          remote.current!.srcObject = stream;
          setOther(stream);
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
  const review = phase === "review",
    recording = phase === "recording";
  const remoteName = peerInfo.name || (host ? "Guest" : "Host");
  const copy = () =>
    navigator.clipboard.writeText(invite).then(
      () => {
        setCopied(true);
        setTimeout(() => setCopied(false), 2500);
      },
      () => setStatus("Select the link to copy it manually."),
    );
  const showNotes =
    host &&
    journal &&
    state.captions &&
    (review || recording || phase === "saving");
  const av = (
    <>
      <button
        aria-label={muted ? "Unmute" : "Mute"}
        title={muted ? "Unmute" : "Mute"}
        className={muted ? "off" : ""}
        onClick={() => toggle(false)}
      >
        {muted ? <MicOff /> : <Mic />}
        {connected && (
          <span aria-hidden="true" className="mobile-label">
            {muted ? "Unmute" : "Mute"}
          </span>
        )}
      </button>
      <button
        title={camera ? "Turn camera off" : "Turn camera on"}
        aria-label={camera ? "Turn camera off" : "Turn camera on"}
        className={camera ? "" : "off"}
        onClick={() => toggle(true)}
      >
        {camera ? <Video /> : <VideoOff />}
        {connected && (
          <span aria-hidden="true" className="mobile-label">
            {camera ? "Cam off" : "Cam on"}
          </span>
        )}
      </button>
    </>
  );
  return (
    <section
      className={
        "clips" + (focus ? " take-screen" : "") + (review ? " cutting" : "")
      }
    >
      {!active && (
        <>
          <div className="call-cover">
            <Horizon />
            <div className="call-title">
              <div className="call-eyebrow">
                <AudioLines /> MDT &nbsp;/&nbsp; PRIVATE CALLS
              </div>
              <h2>
                {host ? (
                  <>
                    Call a<br />
                    <em>friend.</em>
                  </>
                ) : (
                  <>
                    You’re
                    <br />
                    <em>invited.</em>
                  </>
                )}
              </h2>
              <p>
                {host
                  ? "Send a link to a friend, or paste an invite here to join. Friends can use MDT or a browser."
                  : "Check your camera and microphone before you join the conversation."}
              </p>
              <button
                className="sun-btn"
                aria-label={host ? "Host a call" : "Join call"}
                onClick={join}
              >
                <Video />
                {host ? "Host a call" : "Join call"}
                <ArrowUpRight />
              </button>
            </div>
            {dismiss && (
              <button className="dismiss-invite" onClick={dismiss}>
                Back to Clips
              </button>
            )}
            <div className="cover-foot">
              <LockKeyhole /> Recording starts only when you both agree.
            </div>
          </div>
          {host && <Recordings />}
        </>
      )}
      {status && (
        <div className="room-alert" role="status">
          {status}
          <button aria-label="Dismiss" onClick={() => setStatus("")}>
            <X />
          </button>
        </div>
      )}
      <div
        hidden={!active}
        className={"room-shell" + (connected && !review ? " live-room" : "")}
      >
        <div className="room-bar">
          <span>
            <i />
            {connected ? (
              <>
                <span className={recording ? "call-elapsed" : ""}>
                  <Timer />
                </span>
                {recording ? (
                  <b className="on-air">
                    <span>Recording</span> <Timer />
                  </b>
                ) : review ? (
                  "Still connected"
                ) : (
                  "In call"
                )}
              </>
            ) : invite ? (
              "Waiting for your guest"
            ) : preview ? (
              "Camera check"
            ) : (
              "Getting ready"
            )}
          </span>
          <span>
            <span className="privacy">
              <LockKeyhole />
              {connected ? "Private call" : "Only you"}
            </span>
            {connected && !review && !split && (
              <button
                aria-label={hideSelf ? "Show self view" : "Hide self view"}
                title={hideSelf ? "Show self view" : "Hide self view"}
                onClick={() => setHideSelf(!hideSelf)}
              >
                {hideSelf ? <Eye /> : <EyeOff />}
              </button>
            )}
            {connected && !review && (
              <button
                title={split ? "Spotlight your friend" : "Side by side"}
                aria-label={split ? "Spotlight your friend" : "Side by side"}
                onClick={() => setSplit(!split)}
              >
                {split ? <PictureInPicture2 /> : <Columns2 />}
              </button>
            )}
            {!review && stream && (
              <button
                title={fit ? "Fill frames" : "Fit full video"}
                aria-label={fit ? "Fill frames" : "Fit full video"}
                aria-pressed={fit}
                onClick={() => setFit(!fit)}
              >
                <Scan />
              </button>
            )}
            <button
              title={focus ? "Exit focus mode" : "Focus mode"}
              aria-label={focus ? "Exit focus mode" : "Focus mode"}
              onClick={() => setFocus(!focus)}
            >
              {focus ? <Minimize2 /> : <Maximize2 />}
            </button>
            {!connected && (
              <button aria-label="Close" onClick={() => end("")}>
                <X />
              </button>
            )}
          </span>
        </div>
        <div className={"call-layout" + (showNotes ? " with-notes" : "")}>
          <div className="room-body">
            <div
              className={
                "call-stage" +
                (connected ? " paired" : "") +
                (connected && !review && !split ? " spotlight" : "") +
                (fit ? " full-frame" : "")
              }
            >
              <div
                className="call-feed"
                data-corner={corner}
                data-concealed={!split && connected && !review && hideSelf}
              >
                <video
                  ref={local}
                  autoPlay
                  muted
                  playsInline
                  style={{ opacity: camera ? 1 : 0 }}
                />
                {connected && !review && !split && !hideSelf && (
                  <button
                    className="move-self"
                    aria-label="Move self view to another corner"
                    title="Drag to a corner or use arrow keys"
                    onPointerDown={(e) => {
                      if (!e.isPrimary || e.button !== 0) return;
                      const el = e.currentTarget;
                      const box = el.getBoundingClientRect();
                      drag.current = {
                        x: e.clientX - box.left,
                        y: e.clientY - box.top,
                      };
                      el.setPointerCapture(e.pointerId);
                    }}
                    onPointerMove={moveSelf}
                    onPointerUp={dropSelf}
                    onPointerCancel={dropSelf}
                    onLostPointerCapture={dropSelf}
                    onKeyDown={(e) => {
                      const el = e.currentTarget.parentElement!;
                      const top =
                          el.offsetTop < el.parentElement!.clientHeight / 2,
                        left =
                          el.offsetLeft < el.parentElement!.clientWidth / 2;
                      if (!e.key.startsWith("Arrow")) return;
                      e.preventDefault();
                      e.stopPropagation();
                      const vertical =
                        e.key === "ArrowUp" || e.key === "ArrowDown";
                      setCorner(
                        ((vertical ? e.key === "ArrowUp" : top)
                          ? "top"
                          : "bottom") +
                          ((vertical ? left : e.key === "ArrowLeft")
                            ? "-left"
                            : "-right"),
                      );
                    }}
                    onClick={(e) => {
                      if (!e.detail)
                        setCorner(
                          (c) =>
                            ({
                              "top-left": "top-right",
                              "top-right": "bottom-right",
                              "bottom-right": "bottom-left",
                            })[c] || "top-left",
                        );
                    }}
                  />
                )}
                {!camera && <div className="cam-off">{name[0] || "Y"}</div>}
                <div className="who">
                  {muted ? (
                    <MicOff />
                  ) : (
                    <Meter
                      key={stream?.getAudioTracks()[0]?.id}
                      stream={stream}
                    />
                  )}
                  {name.trim() ? name + " · You" : "You"}
                </div>
              </div>
              <div hidden={!connected} className="call-feed">
                <video
                  ref={remote}
                  autoPlay
                  playsInline
                  style={{ opacity: peerInfo.camera ? 1 : 0 }}
                />
                {hideSelf && !split && !review && (
                  <span className="hidden-hint" role="status">
                    {camera ? "Self view hidden · Camera on" : "Camera off"}
                  </span>
                )}
                {saved && (
                  <span className="save-feedback" role="status">
                    <Check /> Marked at{" "}
                    {timeLabel(state.marks[state.marks.length - 1] || 0)}
                  </span>
                )}
                {!peerInfo.camera && (
                  <div className="cam-off">{remoteName[0]}</div>
                )}
                <div className="who">
                  {peerInfo.muted ? <MicOff /> : <Meter stream={other} />}
                  {remoteName}
                </div>
              </div>
              {!connected && (
                <div className="green-room">
                  {preview && stream ? (
                    <>
                      <div className="call-eyebrow">
                        <Headphones /> SOUND & VIDEO
                      </div>
                      <h2>Ready to talk?</h2>
                      <input
                        placeholder="Your name (optional)"
                        aria-label="Your name"
                        value={name}
                        onChange={(e) => setName(e.target.value)}
                        maxLength={40}
                      />
                      <Devices stream={stream} fail={setStatus} />
                      <div className="setup-actions">
                        {av}
                        <button className="sun-btn" onClick={start}>
                          {host ? "Create invite" : "Enter room"}
                          <ChevronRight />
                        </button>
                      </div>
                      <p>
                        {host
                          ? "Your camera and mic go live when the first person with your link joins."
                          : "Your camera and mic go live when you enter."}
                      </p>
                    </>
                  ) : invite ? (
                    <>
                      <div className="call-eyebrow">
                        <Link2 /> ONE GUEST
                      </div>
                      <h2>Send your link.</h2>
                      <p>
                        Share it privately. The first person to open it and join
                        will appear here.
                      </p>
                      <div className="invite-box">
                        <input
                          type={reveal ? "text" : "password"}
                          autoComplete="off"
                          aria-label="Private call link"
                          value={invite}
                          readOnly
                          onFocus={(e) => e.target.select()}
                        />
                        <button
                          aria-label={reveal ? "Hide link" : "Show link"}
                          onClick={() => showLink(!reveal)}
                        >
                          {reveal ? <EyeOff /> : <Eye />}
                        </button>
                      </div>
                      <div className="invite-time">
                        <Expiry at={expires.current} />
                      </div>
                      <div className="setup-actions">
                        {av}
                        <button className="sun-btn" onClick={copy}>
                          {copied ? <Check /> : <Copy />}
                          {copied ? "Copied" : "Copy invite"}
                        </button>
                      </div>
                      {renderInvite?.(invite, expires.current)}
                    </>
                  ) : (
                    <LoaderCircle />
                  )}
                </div>
              )}
            </div>
            {connected && (
              <>
                {phase === "request" && (
                  <div className="ask-room">
                    <p>
                      {host
                        ? "Waiting for permission…"
                        : "Allow the host to save both cameras and voices on their device?"}{" "}
                      {state.captions && "Includes a local English transcript."}
                    </p>
                    <button onClick={() => send({ type: "decline" })}>
                      {host ? "Cancel request" : "Keep off record"}
                    </button>
                    {!host && (
                      <button
                        className="sun-btn"
                        onClick={() => send({ type: "consent", revision })}
                      >
                        Allow recording
                      </button>
                    )}
                  </div>
                )}
                {!host && state.processor && (
                  <div className="ask-room">
                    <p>
                      Allow {state.processor} to analyze this transcript for
                      notes and clip drafts?{" "}
                      {state.processor === "local"
                        ? "Uses the host’s local model server. Confirm it runs offline."
                        : "The full transcript may be sent to a cloud provider."}
                    </p>
                    {[false, true].map((allow) => (
                      <button
                        key={String(allow)}
                        onClick={() =>
                          send({ type: "answer", allow, id: state.requestId })
                        }
                      >
                        {allow ? "Allow analysis" : "Decline"}
                      </button>
                    ))}
                  </div>
                )}
                <div className="room-dock">
                  {av}
                  {host && phase === "live" && (
                    <>
                      <button
                        aria-label={
                          checking
                            ? "Loading…"
                            : state.captions
                              ? "Transcript on"
                              : "Transcribe"
                        }
                        aria-pressed={state.captions}
                        disabled={checking}
                        title="Transcribe in English on this device with Parakeet"
                        onClick={captions}
                      >
                        <Captions />
                        <span aria-hidden="true" className="mobile-label">
                          {state.captions ? "CC on" : "Captions"}
                        </span>
                        <span className="desktop-label">
                          {checking
                            ? "Loading…"
                            : state.captions
                              ? "Transcript on"
                              : "Transcribe"}
                        </span>
                      </button>
                      <button
                        aria-label="Request recording"
                        disabled={checking}
                        onClick={() =>
                          sync({ phase: "request", revision: revision + 1 })
                        }
                      >
                        <Circle className="request-icon" />
                        <span aria-hidden="true" className="mobile-label">
                          Record
                        </span>
                        <span className="desktop-label">Request recording</span>
                      </button>
                    </>
                  )}
                  {host && state.captions && (recording || review) && (
                    <button
                      aria-label="Transcript"
                      aria-pressed={journal}
                      onClick={() => openJournal(!journal)}
                    >
                      <AudioLines />
                      <span aria-hidden="true" className="mobile-label">
                        Notes
                      </span>
                      <span className="desktop-label">Transcript</span>
                    </button>
                  )}
                  {recording && (
                    <>
                      <button
                        aria-label={"Save that bit · " + state.marks.length}
                        className="sun-btn"
                        onClick={() => send({ type: "mark" })}
                      >
                        {saved ? <Check /> : <Bookmark />}
                        <span aria-hidden="true" className="mobile-label">
                          {saved ? "Saved" : "Save"}
                        </span>
                        <span className="desktop-label">
                          Save that bit · {state.marks.length}
                        </span>
                      </button>
                      <button
                        aria-label="Stop recording"
                        onClick={() => send({ type: "stop" })}
                      >
                        <Square className="red-dot" />
                        <span aria-hidden="true" className="mobile-label">
                          Stop rec
                        </span>
                        <span className="desktop-label">Stop recording</span>
                      </button>
                    </>
                  )}
                  {phase === "saving" && <span>Finishing recording…</span>}
                  <button
                    className="hangup"
                    aria-label="End call"
                    title="End call"
                    onClick={() => end("Call ended")}
                  >
                    <Phone style={{ transform: "rotate(135deg)" }} />
                    <span aria-hidden="true" className="mobile-label">
                      End
                    </span>
                  </button>
                </div>
              </>
            )}
            {review && (
              <Review
                key={revision}
                state={state}
                host={host}
                url={url}
                send={send}
                render={render}
                busy={busy}
                download={download}
                projectId={project.current}
                suggestions={analysis?.clips}
              />
            )}
          </div>
          {showNotes && (
            <Journal
              close={() => openJournal(false)}
              guest={remoteName}
              lines={lines}
              result={analysis}
              waiting={working}
              review={review}
              provider={state.processor}
              request={(processor) =>
                sync({ processor, requestId: crypto.randomUUID() })
              }
              cancel={() => sync({ processor: "", requestId: "" })}
            />
          )}
        </div>
      </div>
    </section>
  );
}
