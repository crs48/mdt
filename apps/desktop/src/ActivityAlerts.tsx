import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Button } from "./components/ui";

export function useActivityAlerts(
  desktop: boolean,
  open: boolean,
  setOpen: (value: boolean) => void,
) {
  const [version, setVersion] = useState(0);
  const [seen, setSeen] = useState(0);
  useEffect(() => {
    if (open) setSeen(version);
  }, [open, version]);
  useEffect(() => {
    if (!desktop) return;
    const subscriptions = [
      listen("new-activity", () => setVersion((v) => v + 1)),
      listen("open-activity", () => setOpen(true)),
    ].map((p) => p.catch(() => undefined));
    return () => {
      subscriptions.forEach((p) => void p.then((stop) => stop?.()));
    };
  }, [desktop, setOpen]);
  return { version, unread: !open && seen !== version };
}

export function ActivityAlerts({
  expanded,
  customize,
}: {
  expanded?: boolean;
  customize?: () => void;
}) {
  const [enabled, setEnabled] = useState<boolean>();
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");
  useEffect(() => {
    let active = true;
    invoke<boolean>("desktop_alerts")
      .then((value) => {
        if (active) setEnabled(value);
      })
      .catch((e) => {
        if (active) setMessage(String(e));
      });
    return () => {
      active = false;
    };
  }, []);
  async function change(test = false) {
    setBusy(true);
    setMessage("");
    try {
      const active = await invoke<boolean>(
        "desktop_alerts",
        test ? { test: true } : { enabled: !enabled },
      );
      setEnabled(active);
      if (test)
        setMessage(
          "Test requested. If no banner appears, check system notification settings for MDT.",
        );
    } catch (e) {
      setMessage(String(e));
    } finally {
      setBusy(false);
    }
  }
  return (
    <section className="activity-alerts">
      <div>
        <strong>Desktop notifications</strong>
        {customize && (
          <Button variant="ghost" onClick={customize}>
            Customize
          </Button>
        )}
        {enabled && (
          <Button variant="ghost" disabled={busy} onClick={() => change(true)}>
            Send test
          </Button>
        )}
        <button
          type="button"
          role="switch"
          aria-label="Desktop notifications"
          aria-checked={!!enabled}
          disabled={enabled === undefined || busy}
          onClick={() => change()}
        />
      </div>
      <p>
        {enabled
          ? "Keep MDT running or minimized to receive alerts after sync."
          : "Alerts are off on this device. Your preferences will apply when you turn them on."}
      </p>
      {message && <p role="status">{message}</p>}
      {expanded && <Preferences />}
    </section>
  );
}

const events = [
  ["replies", "Replies"],
  ["quotes", "Quotes"],
  ["likes", "Likes"],
  ["reposts", "Reposts"],
  ["bookmarks", "Public bookmarks"],
] as const;
type Mode = "banner" | "bell" | "off";
type Delivery = Record<(typeof events)[number][0], Mode>;
type Preferences = Delivery & {
  following_only: boolean;
  while_focused: boolean;
  private_banners: boolean;
  quiet: boolean;
  start: number;
  end: number;
  paused_until: number;
};
const modes = [
  ["banner", "Banner"],
  ["bell", "Bell only"],
  ["off", "Off"],
] as const;
const all: Delivery = {
  replies: "banner",
  quotes: "banner",
  likes: "banner",
  reposts: "banner",
  bookmarks: "banner",
};
const presets: Record<string, Delivery> = {
  Everything: all,
  Conversations: { ...all, likes: "bell", reposts: "bell", bookmarks: "off" },
  "Bell only": {
    replies: "bell",
    quotes: "bell",
    likes: "bell",
    reposts: "bell",
    bookmarks: "bell",
  },
};
function clock(minutes: number) {
  return [Math.floor(minutes / 60), minutes % 60]
    .map((n) => String(n).padStart(2, "0"))
    .join(":");
}
function Preferences() {
  const [prefs, setPrefs] = useState<Preferences>();
  const [error, setError] = useState("");
  const queue = useRef(Promise.resolve());
  const saved = useRef<Preferences | undefined>(undefined);
  const revision = useRef(0);
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    let active = true;
    invoke<Preferences>("alert_preferences")
      .then((p) => {
        if (active) {
          saved.current = p;
          setPrefs(p);
        }
      })
      .catch((e) => {
        if (active) setError(String(e));
      });
    const timer = window.setInterval(() => setNow(Date.now()), 15000);
    return () => {
      active = false;
      window.clearInterval(timer);
    };
  }, []);
  if (!prefs) return <p role="status">{error || "Loading preferences…"}</p>;
  const p = prefs;
  function save(patch: Partial<Preferences>) {
    const preferences = { ...p, ...patch };
    const current = ++revision.current;
    setPrefs(preferences);
    setError("");
    // Preserve keyboard focus and write rapid changes in order.
    queue.current = queue.current.then(async () => {
      try {
        await invoke("alert_preferences", { preferences });
        saved.current = preferences;
      } catch (e) {
        if (revision.current === current) {
          setPrefs(saved.current);
          setError("Couldn’t save changes. " + String(e));
        }
      }
    });
  }
  function toggle(
    key: "while_focused" | "private_banners" | "quiet",
    label: string,
  ) {
    return (
      <label className="alert-row">
        {label}
        <button
          type="button"
          role="switch"
          aria-checked={p[key]}
          aria-label={label}
          onClick={() => save({ [key]: !p[key] })}
        />
      </label>
    );
  }
  const paused = p.paused_until * 1000 > now;
  return (
    <fieldset className="alert-prefs">
      {error && <p role="alert">{error}</p>}
      <div className="alert-row">
        <strong>Activity on your posts</strong>
        <select
          aria-label="Activity preset"
          value={
            Object.keys(presets).find((name) =>
              events.every(([k]) => p[k] === presets[name][k]),
            ) ?? ""
          }
          onChange={(e) => save(presets[e.target.value])}
        >
          <option disabled value="">
            Custom
          </option>
          {Object.keys(presets).map((name) => (
            <option key={name}>{name}</option>
          ))}
        </select>
      </div>
      {events.map(([key, label]) => (
        <div className="alert-row" key={key}>
          {label}
          <div className="alert-modes" role="group" aria-label={label}>
            {modes.map(([mode, text]) => (
              <button
                type="button"
                key={mode}
                aria-pressed={p[key] === mode}
                onClick={() => save({ [key]: mode })}
              >
                {text}
              </button>
            ))}
          </div>
        </div>
      ))}
      <p>
        Banner also marks the bell. Bell only adds a dot in MDT. Off keeps the
        event in Activity without an alert.
      </p>
      <label className="alert-row">
        Notify me about
        <select
          aria-label="Notify me about"
          value={p.following_only ? "following" : "everyone"}
          onChange={(e) =>
            save({ following_only: e.target.value === "following" })
          }
        >
          <option value="everyone">Everyone</option>
          <option value="following">People I follow</option>
        </select>
      </label>
      <div className="alert-row alert-heading">
        <strong>Desktop banners</strong>
        {paused ? (
          <Button variant="ghost" onClick={() => save({ paused_until: 0 })}>
            Resume now
          </Button>
        ) : (
          <select
            aria-label="Pause banners"
            value=""
            onChange={(e) =>
              save({
                paused_until:
                  Math.floor(Date.now() / 1000) + Number(e.target.value) * 60,
              })
            }
          >
            <option value="" disabled>
              Pause for…
            </option>
            {[15, 30, 60, 120, 480, 1440].map((m) => (
              <option value={m} key={m}>
                {m < 60
                  ? m + " minutes"
                  : m === 60
                    ? "1 hour"
                    : m / 60 + " hours"}
              </option>
            ))}
          </select>
        )}
      </div>
      {paused && (
        <p role="status">
          Paused until{" "}
          {new Date(p.paused_until * 1000).toLocaleString(undefined, {
            weekday: "short",
            hour: "numeric",
            minute: "2-digit",
          })}
        </p>
      )}
      {toggle("while_focused", "Show banners while using MDT")}
      {toggle("private_banners", "Hide activity types and counts")}
      <p className="alert-sample">
        MDT ·{" "}
        {p.private_banners
          ? "New activity on your posts"
          : "2 replies · 3 likes"}
      </p>
      {toggle("quiet", "Daily quiet hours")}
      {p.quiet && (
        <div className="alert-times">
          {(["start", "end"] as const).map((k, i) => (
            <label key={k}>
              {i ? "Until" : "From"}
              <input
                type="time"
                value={clock(p[k])}
                onChange={(e) => {
                  if (!e.target.value) return;
                  const [h, m] = e.target.value.split(":").map(Number);
                  save({ [k]: h * 60 + m });
                }}
              />
            </label>
          ))}
        </div>
      )}
      <p>
        {p.quiet &&
          (p.start === p.end
            ? "Banners are muted all day. "
            : "Times follow this device’s local clock. ")}
        Quiet hours and pauses silence banners only. Missed banners won’t be
        replayed.
      </p>
    </fieldset>
  );
}
