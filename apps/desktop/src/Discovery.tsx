import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Check, CircleAlert, Pause, Radar, ShieldCheck } from "lucide-react";
import { Button, Field, FieldLabel, Input } from "./components/ui";

type Config = {
  url: string;
  enabled: boolean;
  cache_posts: boolean;
  sync_connections: boolean;
  bluesky_fallback: boolean;
};
export type Match = {
  binding: {
    author: string;
    handle: string;
    platform: string;
    account: string;
    expires_at: number;
  };
  new: boolean;
  first_seen: number;
  last_sync: number;
};
type Snapshot = {
  config: Config;
  progress: {
    status: string;
    detail: string;
    checked_at: number;
    matched: number;
    received: number;
    cached: number;
    media_received?: number;
    primary_error?: string;
    bluesky?: { status: string; detail: string };
  };
  matches: Match[];
  busy: boolean;
};

const request = <T,>(request: Record<string, unknown>) =>
  invoke<T>("network_request", { request });

export function useDiscovery(
  onChanged: () => Promise<void>,
  notice: (message: string) => void,
) {
  const [state, setState] = useState<Snapshot>();
  const [unavailable, setUnavailable] = useState(false);
  const [operation, setOperation] = useState<
    "configure" | "discover" | "seen"
  >();
  const [error, setError] = useState("");
  const running = useRef(false);
  const sequence = useRef(0);
  const lastCheck = useRef<number | "checking" | undefined>(undefined);
  const load = useCallback(async () => {
    const id = ++sequence.current;
    try {
      const next = await request<Snapshot>({ method: "network_status" });
      if (id === sequence.current) {
        setState(next);
        setUnavailable(false);
        // A background discovery run can add follows while Network is open.
        if (next.busy) {
          // The very first poll may be partway through a download.
          lastCheck.current = "checking";
        } else {
          const previous = lastCheck.current;
          lastCheck.current = next.progress.checked_at;
          if (
            !running.current &&
            previous !== undefined &&
            previous !== lastCheck.current
          ) {
            setError("");
            void onChanged().catch((e) => setError(String(e)));
          }
        }
      }
    } catch {
      if (id === sequence.current) setUnavailable(true);
    }
  }, [onChanged]);
  useEffect(() => {
    let pending = false;
    async function update() {
      if (running.current || pending || document.hidden) return;
      pending = true;
      await load();
      pending = false;
    }
    void update();
    const timer = setInterval(update, 5000);
    document.addEventListener("visibilitychange", update);
    return () => {
      sequence.current++;
      clearInterval(timer);
      document.removeEventListener("visibilitychange", update);
    };
  }, [load]);

  async function run(action: NonNullable<typeof operation>, config?: Config) {
    if (running.current || state?.busy) return false;
    running.current = true;
    sequence.current++;
    setOperation(action);
    setError("");
    try {
      let warning: string | undefined;
      if (config) {
        const configured = await request<{ cleanup_warning?: string }>({
          method: "tracker_configure",
          ...config,
        });
        warning = configured.cleanup_warning;
        window.dispatchEvent(new Event("mdt-community"));
      }
      if (action === "seen") {
        await request({ method: "network_seen" });
      } else if (action === "discover" || config?.enabled) {
        const result = await request<Snapshot["progress"]>({
          method: "discover",
        });
        if (result.status !== "needs_attention" && !warning) {
          notice(
            `${result.matched} new ${result.matched === 1 ? "match" : "matches"} · ${result.received} ${result.received === 1 ? "post" : "posts"} downloaded · ${result.cached} cached`,
          );
        }
        window.dispatchEvent(new Event("mdt-community"));
        await onChanged();
      }
      if (warning) notice(warning);
      return true;
    } catch (e) {
      setError(String(e));
      return false;
    } finally {
      await load();
      running.current = false;
      setOperation(undefined);
    }
  }
  return {
    state,
    error,
    unavailable,
    load,
    run,
    operation,
    busy: !!operation || !!state?.busy,
  };
}

export type DiscoveryState = ReturnType<typeof useDiscovery>;

export function discoveryLabel({
  state,
  unavailable,
  operation,
}: DiscoveryState) {
  if (unavailable) return "Status unavailable";
  if (operation === "configure" || operation === "discover" || state?.busy)
    return "Checking";
  if (!state) return "Loading";
  if (!state.config.enabled) return "Discovery paused";
  switch (state.progress.status) {
    case "connected":
      return "Connected";
    case "fallback":
      return "Bluesky backup";
    case "needs_attention":
      return "Needs attention";
    case "interrupted":
      return "Interrupted";
    default:
      return "Connecting";
  }
}

export function DiscoverySettings({
  discovery,
  initial,
  close,
}: {
  discovery: DiscoveryState;
  initial: Config;
  close: () => void;
}) {
  const [draft, edit] = useState(initial);
  const { state, busy, run, error } = discovery;
  const url = draft.url.trim().replace(/\/$/, "");
  const changed =
    url !== initial.url ||
    draft.sync_connections !== initial.sync_connections ||
    draft.cache_posts !== initial.cache_posts ||
    draft.bluesky_fallback !== initial.bluesky_fallback;
  const options = [
    [
      "cache_posts",
      "Keep public copies online",
      "Let the tracker serve your public posts and media while you’re offline.",
    ],
    [
      "sync_connections",
      "Automatically follow and sync",
      "Follow people you already follow on connected platforms and download their posts.",
    ],
    [
      "bluesky_fallback",
      "Use Bluesky as backup",
      "When this device can share, publish a signed connection record on Bluesky. It expires within 15 minutes and stays out of your feed.",
    ],
  ] as const;
  const progress = state?.progress;
  async function save(next: Config) {
    if (await run("configure", next)) close();
  }
  return (
    <form
      className="net-form net-discovery-form"
      onSubmit={(e) => {
        e.preventDefault();
        if (url && !busy) void save({ ...draft, url, enabled: true });
      }}
    >
      <p>
        Find verified MDT accounts among your imported contacts, followers and
        people you follow.
      </p>
      <Field>
        <FieldLabel>Tracker</FieldLabel>
        <Input
          required
          disabled={busy}
          value={draft.url}
          onValueChange={(url) => edit({ ...draft, url })}
          placeholder="https://tracker.mdt.sh"
        />
      </Field>
      {url && url !== initial.url && (
        <p className="net-warning">
          <CircleAlert /> Changing trackers clears previous matches and the
          tracker’s cache records on this device.
        </p>
      )}
      <div className="net-preferences">
        {options.map(([key, title, info]) => (
          <label key={key}>
            <span>
              <strong>{title}</strong>
              <small>{info}</small>
            </span>
            <input
              type="checkbox"
              role="switch"
              aria-label={title}
              disabled={busy}
              checked={draft[key]}
              onChange={(e) => edit({ ...draft, [key]: e.target.checked })}
            />
          </label>
        ))}
      </div>
      <p className="net-privacy">
        <ShieldCheck /> Discovery indexes your public profile and peer location.
        Phone numbers and email addresses stay on this device.
      </p>
      {initial.enabled && progress && (
        <details className="net-check">
          <summary>Last discovery check</summary>
          <p>{progress.detail || "Waiting for the first check."}</p>
          {!!progress.checked_at && (
            <small>
              {new Date(progress.checked_at * 1000).toLocaleString()} ·{" "}
              {progress.matched} new{" "}
              {progress.matched === 1 ? "match" : "matches"} ·{" "}
              {progress.received} posts · {progress.media_received ?? 0} files ·{" "}
              {progress.cached} cached
            </small>
          )}
          {progress.primary_error && <p>{progress.primary_error}</p>}
          {initial.bluesky_fallback && progress.bluesky?.detail && (
            <p>{progress.bluesky.detail}</p>
          )}
        </details>
      )}
      {error && <p role="alert">{error}</p>}
      <footer>
        {initial.enabled && (
          <Button
            type="button"
            variant="ghost"
            disabled={busy}
            onClick={() => void save({ ...initial, enabled: false })}
          >
            <Pause />
            Pause discovery
          </Button>
        )}
        <Button type="submit" variant="primary" disabled={!url || busy}>
          {changed && initial.enabled ? <Check /> : <Radar />}
          {busy
            ? "Working…"
            : !initial.enabled
              ? "Enable discovery"
              : changed
                ? "Save and find people"
                : "Find people"}
        </Button>
      </footer>
    </form>
  );
}
