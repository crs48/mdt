import { useEffect, useState } from "react";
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

export function ActivityAlerts() {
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
        Keep MDT running or minimized. When you’re away, synced replies, likes,
        quotes, reposts and public bookmarks appear as grouped alerts. Names and
        post text stay hidden.
      </p>
      {message && <p role="status">{message}</p>}
    </section>
  );
}
