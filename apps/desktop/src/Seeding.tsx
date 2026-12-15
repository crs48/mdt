import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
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
  const { status, busy, error, change, enabled, serving, dedicated } = controls;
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
          ? "Checking device…"
          : serving
            ? "Seeding public posts and media"
            : `Paused · ${status.paused_reason ?? "Seeding is unavailable"}`}
      </p>
      <p className="small">
        {status?.mobile
          ? "Your phone shares only while plugged in, on unmetered Wi-Fi, and with MDT open. Low Power Mode pauses sharing too. You can read, post, import, and download while sharing is paused."
          : "Help others download public posts and media stored here. Turning this off leaves reading, posting, and downloading available."}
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
      {status && !status.mobile ? (
        <>
          <div className="seeding-heading">
            <span>Dedicated seeder</span>
            <button
              className="net-toggle"
              role="switch"
              aria-checked={dedicated}
              aria-label="Dedicated seeder on unmetered internet"
              disabled={busy}
              onClick={() =>
                void change(
                  dedicated ? "auto" : "full",
                  dedicated ? undefined : "unmetered",
                )
              }
            />
          </div>
          <p className="small">
            Offer extra bandwidth even when your ratio is above one. Turn on
            only with unmetered internet. This allows larger uploads, including
            on battery.
          </p>
        </>
      ) : null}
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
