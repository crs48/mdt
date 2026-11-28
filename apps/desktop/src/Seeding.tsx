import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Button } from "./components/ui";

type Status = {
  config: {
    mode: "auto" | "off" | "light" | "full";
    network: "unknown" | "metered" | "unmetered";
  };
  mobile: boolean;
  paused_reason: string | null;
  limits: { connections: number };
  traffic?: {
    uploaded_bytes: number;
    downloaded_bytes: number;
    ratio: number | null;
    checkpoint_error: string | null;
  };
};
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
const size = (bytes: number) => {
  const unit = Math.min(
    4,
    Math.floor(Math.log(Math.max(bytes, 1)) / Math.log(1024)),
  );
  return `${(bytes / 1024 ** unit).toLocaleString(undefined, { maximumFractionDigits: 1 })} ${["B", "KB", "MB", "GB", "TB"][unit]}`;
};

export function Seeding() {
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
  return (
    <section className="seeding-card" aria-labelledby="seeding-heading">
      <div className="seeding-heading">
        <h3 id="seeding-heading">Share with the network</h3>
        <Button
          variant="secondary"
          role="switch"
          aria-checked={enabled && !!status}
          aria-label="Allow seeding"
          disabled={!status || busy}
          onClick={() => void change(enabled ? "off" : "auto")}
        >
          {enabled && status ? "On" : "Off"}
        </Button>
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
      {status?.traffic ? (
        <p className="small">
          Shared with peers {size(status.traffic.uploaded_bytes)} · Downloaded{" "}
          {size(status.traffic.downloaded_bytes)}
          {status.traffic.ratio !== null
            ? ` · Ratio ${status.traffic.ratio.toFixed(2)}`
            : ""}
          <br />A sharing preference, never a requirement to download.
        </p>
      ) : null}
      {status && !status.mobile ? (
        <>
          <div className="seeding-heading">
            <span>Dedicated seeder</span>
            <Button
              variant="secondary"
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
            >
              {dedicated ? "On" : "Off"}
            </Button>
          </div>
          <p className="small">
            Offer extra bandwidth even when your ratio is above one. Turn on
            only with unmetered internet; this allows larger uploads, including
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
