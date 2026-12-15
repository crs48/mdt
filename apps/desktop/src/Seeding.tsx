import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Button } from "./components/ui";
import "./seeding.css";
import { ratio, size, type SeedingStatus, type Traffic } from "./transferStats";

type Status = SeedingStatus & { traffic?: Traffic };
const request = (
  mode?: Status["config"]["mode"],
  network?: Status["config"]["network"],
) =>
  invoke<Status>("network_request", {
    request: {
      method: "seeding",
      mode: mode ?? null,
      network: network ?? null,
    },
  });

export function useSeeding() {
  const [status, setStatus] = useState<Status>();
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    if (busy) return;
    let active = true;
    let loading = false;
    const update = async () => {
      if (document.hidden || loading) return;
      loading = true;
      try {
        const next = await request();
        if (active) {
          setStatus(next);
          setError("");
        }
      } catch (error) {
        if (active) setError(String(error));
      } finally {
        loading = false;
      }
    };
    void update();
    const timer = setInterval(() => void update(), 5000);
    document.addEventListener("visibilitychange", update);
    return () => {
      active = false;
      clearInterval(timer);
      document.removeEventListener("visibilitychange", update);
    };
  }, [busy]);
  const enabled = status?.config.mode !== "off";
  const serving = (status?.limits.connections ?? 0) > 0;
  const dedicated =
    status?.config.mode === "full" && status.config.network === "unmetered";
  const change = async (
    mode: Status["config"]["mode"],
    network?: Status["config"]["network"],
  ) => {
    setBusy(true);
    try {
      setStatus(await request(mode, network));
      setError("");
    } catch (error) {
      setError(String(error));
    } finally {
      setBusy(false);
    }
  };
  return {
    status,
    busy,
    error,
    change,
    enabled: !!status && enabled,
    serving,
    dedicated,
  };
}

export function Seeding() {
  return <SharingOptions controls={useSeeding()} />;
}

export function SharingOptions({
  controls,
}: {
  controls: ReturnType<typeof useSeeding>;
}) {
  const { status, busy, error, change, enabled, serving } = controls;
  const [inspect, setInspect] = useState(false);
  return (
    <section className="seeding-card" aria-labelledby="seeding-heading">
      <div className="seeding-heading">
        <h3 id="seeding-heading">Share with the network</h3>
        <button
          className="net-toggle"
          role="switch"
          aria-checked={enabled && !!status}
          aria-label="Allow seeding"
          disabled={!status || busy}
          onClick={() => void change(enabled ? "off" : "auto")}
        />
      </div>
      <p role="status">
        {!status
          ? error
            ? "Sharing status unavailable"
            : "Checking device…"
          : serving
            ? "Seeding public posts and media"
            : `Paused · ${status.paused_reason ?? "Seeding is unavailable"}`}
      </p>
      <p className="small">
        {status?.mobile
          ? "Your phone shares only while plugged in, on unmetered Wi-Fi, and with MDT open. Low Power Mode pauses sharing too. You can read, post, import, and download while sharing is paused."
          : "Peers can request public posts and media you’ve published or downloaded. Private imports stay out of peer sharing. Pausing uploads leaves downloads and discovery available. Copies already held by others remain available."}
      </p>
      {status && serving && (
        <div className="seeding-limits">
          <span>
            Upload budget
            <strong>{size(status.limits.bytes_per_minute)}/min</strong>
          </span>
          <span>
            Burst limit<strong>{size(status.limits.burst_bytes)}</strong>
          </span>
          <span>
            Peer limit<strong>{status.limits.connections}</strong>
          </span>
        </div>
      )}
      {status?.traffic ? (
        <p className="small">
          Uploaded {size(status.traffic.uploaded_bytes)} · Downloaded{" "}
          {size(status.traffic.downloaded_bytes)}
          {status.traffic.ratio !== null
            ? ` · Ratio ${ratio(status.traffic.ratio)}`
            : ""}
          <br />
          Your ratio helps MDT decide how much to share. You can download at any
          ratio.
        </p>
      ) : null}
      {status && !status.mobile && (
        <>
          <label className="seed-policy">
            Peer uploads
            <select
              value={status.config.mode}
              disabled={busy}
              onChange={(event) =>
                void change(event.target.value as Status["config"]["mode"])
              }
            >
              <option value="off">Off</option>
              <option value="light">Light</option>
              <option value="plugged">Light when plugged in</option>
              <option value="auto">Automatic</option>
              <option value="full">Dedicated seeder</option>
            </select>
          </label>
          {status.config.mode === "auto" || status.config.mode === "full" ? (
            <>
              <div className="seeding-heading">
                <span>Unmetered internet</span>
                <button
                  className="net-toggle"
                  role="switch"
                  aria-label="Unmetered internet"
                  aria-checked={status.config.network === "unmetered"}
                  disabled={busy}
                  onClick={() =>
                    void change(
                      status.config.mode,
                      status.config.network === "unmetered"
                        ? "metered"
                        : "unmetered",
                    )
                  }
                />
              </div>
              <p className="small muted">
                {status.config.mode === "full"
                  ? "Turn this on to offer extra bandwidth even on battery. Otherwise MDT uses the light budget."
                  : "Turn this on to allow larger uploads when plugged in."}{" "}
                This applies to all connections until you change it.
              </p>
            </>
          ) : status.config.mode === "plugged" ? (
            <p className="small muted">
              MDT checks power about every 30 seconds and pauses when on battery
              or when power is unknown.
            </p>
          ) : null}
        </>
      )}
      <details
        className="seed-inspect"
        onToggle={(event) => setInspect(event.currentTarget.open)}
      >
        <summary>Storage and public files</summary>
        {inspect && <SharingSnapshot />}
      </details>
      {status?.traffic?.checkpoint_error ? (
        <p className="small" role="status">
          Transfer statistics could not be saved.
        </p>
      ) : null}
      {error ? (
        <p role="alert" className="small">
          {error}
        </p>
      ) : null}
    </section>
  );
}

type Usage = {
  posts: number;
  post_limit: number;
  post_bytes: number;
  post_byte_limit: number;
  media_bytes: number;
  media_byte_limit: number;
};
type PublicPage = {
  usage: Usage | null;
  entries: {
    name: string;
    id: string;
    author: string;
    body: string;
    files: { hash: string; name: string; size: number }[];
    withdrawal: boolean;
  }[];
  next: number | null;
};

function SharingSnapshot() {
  const [cursors, setCursors] = useState([0]);
  const [usage, setUsage] = useState<Usage>();
  const [page, setPage] = useState<PublicPage>();
  const [error, setError] = useState("");
  useEffect(() => {
    let active = true;
    setError("");
    setPage(undefined);
    void invoke<PublicPage>("sharing_snapshot", {
      after: cursors[cursors.length - 1],
    })
      .then((data) => {
        if (!active) return;
        if (data.usage) setUsage(data.usage);
        setPage(data);
      })
      .catch((e) => {
        if (active) setError(String(e));
      });
    return () => {
      active = false;
    };
  }, [cursors]);
  return (
    <>
      {usage && (
        <>
          <dl>
            <div>
              <dt>Post data</dt>
              <dd>
                {size(usage.post_bytes)} / {size(usage.post_byte_limit)}
              </dd>
            </div>
            <div>
              <dt>Cached media</dt>
              <dd>
                {size(usage.media_bytes)} / {size(usage.media_byte_limit)}
              </dd>
            </div>
          </dl>
          <p className="small muted">
            {usage.posts.toLocaleString()} of{" "}
            {usage.post_limit.toLocaleString()} posts stored. These quotas
            include private imports and exclude other profile files, such as
            indexes and recordings.
          </p>
        </>
      )}
      <h4>What peers can request when sharing is on</h4>
      <p className="small muted">
        Public post previews in sharing order, including older versions,
        withdrawal notices and available media.
      </p>
      {error ? (
        <p role="alert">{error}</p>
      ) : !page ? (
        <p role="status">Reading this device…</p>
      ) : page.entries.length === 0 ? (
        <p>No public posts on this page.</p>
      ) : (
        <ul>
          {page.entries.map((post) => (
            <li key={post.id}>
              <strong>{post.name}</strong> ·{" "}
              <code title={post.author}>{post.author.slice(0, 8)}</code>
              <div>{post.withdrawal ? "Withdrawal notice" : post.body}</div>
              {post.files.map((file) => (
                <div key={file.hash} className="muted">
                  <bdi>{file.name}</bdi> · {size(file.size)} ·{" "}
                  <code title={file.hash}>{file.hash.slice(0, 12)}</code>
                </div>
              ))}
              <code title={post.id}>Post {post.id.slice(0, 12)}</code>
            </li>
          ))}
        </ul>
      )}
      <div className="seed-pages">
        {cursors.length > 1 && (
          <Button
            variant="secondary"
            onClick={() => setCursors(cursors.slice(0, -1))}
          >
            Previous
          </Button>
        )}
        {page?.next != null && (
          <Button
            variant="secondary"
            onClick={() => setCursors([...cursors, page.next!])}
          >
            Next
          </Button>
        )}
        <Button variant="ghost" onClick={() => setCursors([0])}>
          Refresh
        </Button>
      </div>
    </>
  );
}
