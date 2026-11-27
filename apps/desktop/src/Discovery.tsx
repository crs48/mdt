import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Avatar, Button, Field, FieldLabel, Input } from "./components/ui";
type Config = {
  url: string;
  enabled: boolean;
  cache_posts: boolean;
  sync_connections: boolean;
};
type Match = {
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
  };
  matches: Match[];
  busy: boolean;
};
const request = <T,>(request: Record<string, unknown>) =>
  invoke<T>("network_request", { request });

export function Discovery({
  onChanged,
  onError,
  onNotice,
}: {
  onChanged: () => Promise<void>;
  onError: (message: string) => void;
  onNotice: (message: string) => void;
}) {
  const [state, setState] = useState<Snapshot>();
  const [url, setUrl] = useState("");
  const [cache, setCache] = useState(true);
  const [sync, setSync] = useState(true);
  const [busy, setBusy] = useState(false);
  const [initialized, setInitialized] = useState(false);
  const load = useCallback(
    async () => setState(await request<Snapshot>({ method: "network_status" })),
    [],
  );
  useEffect(() => {
    let active = true;
    const update = () => {
      void request<Snapshot>({ method: "network_status" })
        .then((value) => {
          if (active) setState(value);
        })
        .catch((error) => {
          if (active) onError(String(error));
        });
    };
    update();
    const timer = setInterval(update, 5000);
    return () => {
      active = false;
      clearInterval(timer);
    };
  }, [onError]);
  useEffect(() => {
    if (state && !initialized) {
      setUrl(state.config.url);
      setCache(state.config.cache_posts);
      setSync(state.config.sync_connections);
      setInitialized(true);
    }
  }, [state, initialized]);
  async function run(action: () => Promise<void>) {
    setBusy(true);
    try {
      await action();
      await Promise.all([load(), onChanged()]);
    } catch (error) {
      onError(String(error));
    } finally {
      setBusy(false);
    }
  }
  async function discover() {
    const progress = await request<Snapshot["progress"]>({
      method: "discover",
    });
    if (progress.status === "needs_attention") onError(progress.detail);
    else
      onNotice(
        `${progress.matched} new matches · ${progress.received} posts downloaded · ${progress.cached} posts cached.`,
      );
  }
  return (
    <section className="discovery">
      <h3>Find your people</h3>
      <p>
        Match your imported followers, following, and contacts’ public social
        profiles to verified MDT accounts.
      </p>
      <details className="discovery-settings">
        <summary>
          Discovery settings{" "}
          <span>
            {cache ? "Public copies on" : "Public copies off"} ·{" "}
            {sync ? "Auto-follow on" : "Auto-follow off"}
          </span>
        </summary>
        <Field>
          <FieldLabel>Tracker</FieldLabel>
          <Input
            value={url}
            onValueChange={setUrl}
            placeholder="https://mdt.sh"
            disabled={busy || state?.busy}
          />
        </Field>
        <label>
          <input
            type="checkbox"
            checked={cache}
            onChange={(event) => setCache(event.target.checked)}
          />{" "}
          Keep my public posts and media available while I’m offline
        </label>
        <label>
          <input
            type="checkbox"
            checked={sync}
            onChange={(event) => setSync(event.target.checked)}
          />{" "}
          Follow and download people I already follow
        </label>
      </details>
      <p className="small muted">
        Your public profile and peer location are indexed. Email addresses and
        phone numbers stay on this device.
      </p>
      <div className="provider-actions">
        <Button
          variant="primary"
          disabled={busy || state?.busy || !url.trim()}
          onClick={() =>
            run(async () => {
              await request({
                method: "tracker_configure",
                url: url.trim().replace(/\/$/, ""),
                enabled: true,
                cache_posts: cache,
                sync_connections: sync,
              });
              await discover();
            })
          }
        >
          {state?.config.enabled
            ? state.config.url !== url.trim().replace(/\/$/, "") ||
              state.config.cache_posts !== cache ||
              state.config.sync_connections !== sync
              ? "Save and find people"
              : "Find people"
            : "Enable discovery"}
        </Button>
        {state?.config.enabled && (
          <Button
            disabled={busy || state.busy}
            onClick={() =>
              run(async () => {
                await request({
                  method: "tracker_configure",
                  ...state.config,
                  enabled: false,
                });
              })
            }
          >
            Pause discovery
          </Button>
        )}
      </div>
      {state?.progress.detail && (
        <p className="small" role="status">
          {state.progress.detail}
        </p>
      )}
      {!!state?.matches.length && (
        <>
          <h3>People on MDT</h3>
          {state.matches.some((match) => match.new) && (
            <Button
              variant="ghost"
              onClick={() =>
                run(async () => {
                  await request({ method: "network_seen" });
                })
              }
            >
              Mark notifications read
            </Button>
          )}
          <ul className="discovery-matches">
            {state.matches.map((match) => (
              <li key={match.binding.author}>
                <Avatar name={match.binding.handle} />
                <div>
                  <strong>@{match.binding.handle}</strong>
                  <p className="small muted">
                    {match.binding.expires_at < Date.now() / 1000
                      ? "Verification needs refresh"
                      : "Verified account"}{" "}
                    ·{" "}
                    {match.last_sync
                      ? "Posts downloaded"
                      : "Waiting for a peer"}
                  </p>
                  <code>{match.binding.author.slice(0, 14)}…</code>
                </div>
                {match.new && <span className="pill">Joined MDT</span>}
              </li>
            ))}
          </ul>
        </>
      )}
    </section>
  );
}
