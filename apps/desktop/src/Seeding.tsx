import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Button } from "./components/ui";

type Status = {
  config: { mode: "auto" | "off" | "light" | "full" };
  mobile: boolean;
  paused_reason: string | null;
  limits: { connections: number };
};
const request = (mode?: Status["config"]["mode"]) =>
  invoke<Status>("network_request", {
    request: { method: "seeding", mode: mode ?? null, network: null },
  });

export function Seeding() {
  const [status, setStatus] = useState<Status>();
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  useEffect(() => {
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
  }, []);
  const enabled = status?.config.mode !== "off";
  const serving = (status?.limits.connections ?? 0) > 0;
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
          onClick={async () => {
            setBusy(true);
            try {
              setStatus(await request(enabled ? "off" : "auto"));
              setError("");
            } catch (error) {
              setError(String(error));
            } finally {
              setBusy(false);
            }
          }}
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
      {error ? (
        <p role="alert" className="small">
          {error}
        </p>
      ) : null}
    </section>
  );
}
