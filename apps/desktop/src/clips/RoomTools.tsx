import { useEffect, useRef, useState } from "react";
import {
  X,
  ArrowDown,
  Check,
  Copy,
  Mic,
  Video,
  AudioLines,
  LoaderCircle,
} from "lucide-react";
import type { Caption } from "./captions";
import type { Analysis } from "./notes";
export function timeLabel(ms: number) {
  return [Math.floor(ms / 60000), Math.floor(ms / 1000) % 60]
    .map((x) => String(x).padStart(2, "0"))
    .join(":");
}
export function Timer() {
  const [t] = useState(Date.now);
  const [elapsed, set] = useState(0);
  useEffect(() => {
    const id = setInterval(() => set(Date.now() - t), 500);
    return () => clearInterval(id);
  }, [t]);
  return <time>{timeLabel(elapsed)}</time>;
}
export function Meter({ stream }: { stream: MediaStream | null }) {
  const meter = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    if (!stream?.getAudioTracks().length) return;
    const ac = new AudioContext();
    const src = ac.createMediaStreamSource(stream);
    const analyser = ac.createAnalyser();
    analyser.fftSize = 512;
    src.connect(analyser);
    const bytes = new Uint8Array(512);
    const tile = meter.current?.closest(".call-feed");
    const id = setInterval(() => {
      analyser.getByteTimeDomainData(bytes);
      const level = Math.sqrt(
        bytes.reduce((total, y) => total + (y - 128) ** 2, 0) / bytes.length,
      );
      tile?.classList.toggle("speaking", level > 4);
      meter.current?.style.setProperty(
        "--level",
        Math.min(100, level * 7) + "%",
      );
    }, 80);
    return () => {
      clearInterval(id);
      tile?.classList.remove("speaking");
      src.disconnect();
      void ac.close();
    };
  }, [stream]);
  return (
    <span ref={meter} aria-label="Microphone level" className="sound-meter" />
  );
}

export function Devices({
  stream,
  fail,
}: {
  stream: MediaStream;
  fail: (s: string) => void;
}) {
  const [devices, set] = useState<MediaDeviceInfo[]>([]);
  const [switching, pending] = useState(false);
  useEffect(() => {
    const update = () =>
      navigator.mediaDevices
        .enumerateDevices?.()
        .then(set)
        .catch(() => {});
    update();
    navigator.mediaDevices.addEventListener?.("devicechange", update);
    return () =>
      navigator.mediaDevices.removeEventListener?.("devicechange", update);
  }, []);
  async function change(kind: string, id: string) {
    pending(true);
    try {
      const next = await navigator.mediaDevices.getUserMedia({
        [kind]: id ? { deviceId: { exact: id } } : true,
      });
      const track = next.getTracks()[0],
        old = stream.getTracks().find((t) => t.kind === kind);
      if (!old || old.readyState === "ended") {
        track.stop();
        return;
      }
      track.enabled = old.enabled;
      stream.addTrack(track);
      stream.removeTrack(old);
      old.stop();
      set([...devices]);
    } catch {
      fail("Couldn’t switch devices. Check your permissions and try again.");
    } finally {
      pending(false);
    }
  }
  return (
    <div className="device-picker">
      {["audio", "video"].map((k) => (
        <label key={k}>
          {k === "video" ? <Video /> : <Mic />}
          <select
            aria-label={k === "video" ? "Camera" : "Microphone"}
            disabled={
              switching ||
              !devices.some((d) => d.kind === k + "input" && d.deviceId)
            }
            value={
              stream
                .getTracks()
                .find((t) => t.kind === k)
                ?.getSettings().deviceId || ""
            }
            onChange={(e) => void change(k, e.target.value)}
          >
            <option value="">
              Default {k === "video" ? "camera" : "microphone"}
            </option>
            {devices
              .filter((d) => d.kind === k + "input" && d.deviceId)
              .map((d, i) => (
                <option key={d.deviceId} value={d.deviceId}>
                  {d.label || "Input " + (i + 1)}
                </option>
              ))}
          </select>
        </label>
      ))}
    </div>
  );
}

function Snippet({ text }: { text: string }) {
  const [copied, set] = useState("");
  return (
    <div className="note-copy">
      <p>{text}</p>
      <button
        title="Copy draft"
        aria-label="Copy draft"
        onClick={() =>
          navigator.clipboard.writeText(text).then(
            () => set("done"),
            () => set("failed"),
          )
        }
      >
        {copied === "done" ? (
          <Check />
        ) : copied === "failed" ? (
          "Select text"
        ) : (
          <Copy />
        )}
      </button>
    </div>
  );
}
export function Journal({
  close,
  guest,
  lines,
  result,
  waiting,
  request,
  review,
  provider,
  cancel,
}: {
  close: () => void;
  guest: string;
  lines: Caption[];
  result?: Analysis;
  waiting: boolean;
  request: (provider: "codex" | "claude" | "local") => void;
  review: boolean;
  provider: string;
  cancel: () => void;
}) {
  const [choice, choose] = useState<"codex" | "claude" | "local">("local");
  const scroll = useRef<HTMLDivElement>(null);
  const [paused, setPaused] = useState(false);
  useEffect(() => {
    const box = scroll.current;
    if (!box || paused) return;
    const follow = () => {
      box.scrollTop = box.scrollHeight;
    };
    follow();
    const observer = new ResizeObserver(follow);
    observer.observe(box);
    return () => observer.disconnect();
  }, [lines, paused]);
  return (
    <div className="call-journal">
      <h3>
        <AudioLines /> Transcript{" "}
        <button
          aria-label="Close transcript"
          title="Close transcript"
          onClick={close}
        >
          <X />
        </button>
      </h3>
      <div
        className="journal-lines"
        ref={scroll}
        onScroll={(e) => {
          const el = e.currentTarget;
          setPaused(el.scrollHeight - el.scrollTop - el.clientHeight > 32);
        }}
      >
        {lines.length === 0 && <p>Listening on this device…</p>}
        {lines.map((l, i) => (
          <div key={i} data-speaker={l.speaker}>
            <b>{l.speaker === "host" ? "You" : guest}</b>{" "}
            <time>{timeLabel(l.start)}</time>
            <p>{l.text}</p>
          </div>
        ))}
      </div>
      {paused && (
        <button className="latest" onClick={() => setPaused(false)}>
          <ArrowDown />
          Jump to latest
        </button>
      )}
      {review && lines.length > 0 && (
        <>
          <h3>Session notes</h3>
          <select
            value={choice}
            disabled={waiting || !!provider}
            aria-label="Transcript processor"
            onChange={(e) => choose(e.target.value as typeof choice)}
          >
            <option value="local">Local model</option>
            <option value="codex">Codex CLI</option>
            <option value="claude">Claude CLI</option>
          </select>
          <p>
            {choice === "local"
              ? "Use Vibe’s local server. Check that your model works offline."
              : "Your CLI may send the full transcript to its cloud provider."}{" "}
            Both people must opt in. Drafts stay with the host.
          </p>
          {provider && !waiting ? (
            <button onClick={cancel}>Cancel analysis request</button>
          ) : (
            <button disabled={waiting} onClick={() => request(choice)}>
              {waiting ? (
                <>
                  <LoaderCircle /> Analyzing…
                </>
              ) : (
                "Ask to generate drafts"
              )}
            </button>
          )}
        </>
      )}
      {result && (
        <>
          {result.notes.map((n, i) => (
            <p key={i}>{n}</p>
          ))}
          <h3>Post drafts</h3>
          {result.posts.map((n, i) => (
            <Snippet key={i} text={n} />
          ))}
          <h3>Quotes to verify</h3>
          {result.quotes.map((q, i) => (
            <Snippet
              key={i}
              text={
                q.speaker + " · " + timeLabel(q.start) + " “" + q.text + "”"
              }
            />
          ))}
        </>
      )}
    </div>
  );
}

export function Expiry({ at }: { at: number }) {
  const [now, set] = useState(Date.now);
  useEffect(() => {
    const timer = setInterval(() => set(Date.now()), 500);
    return () => clearInterval(timer);
  }, []);
  return (
    <span>
      Expires in <time>{timeLabel(Math.max(0, at - now))}</time>
    </span>
  );
}
