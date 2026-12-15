import { useEffect, useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { Moon, Leaf } from "lucide-react";
import { Button } from "./components/ui";
import { Sheet } from "./FeedTools";
import "./background.css";

type Preferences = {
  upload: "default" | "light" | "minimal" | "paused";
  connections: "default" | "one" | "two" | "four";
  sync: "default" | "five_minutes" | "fifteen_minutes" | "paused";
  release_previews: boolean;
};
const defaults: Preferences = {
  upload: "default",
  connections: "default",
  sync: "default",
  release_previews: false,
};
const saver: Preferences = {
  upload: "minimal",
  connections: "one",
  sync: "five_minutes",
  release_previews: true,
};

export function useBackgroundPreferences(reportError: (error: string) => void) {
  const [saved, setSaved] = useState<Preferences>();
  useEffect(() => {
    if (!isTauri()) return;
    let active = true;
    invoke<Preferences | null>("background_config")
      .then((config) => {
        if (active && config?.upload) setSaved(config);
      })
      .catch(() => {
        if (active) reportError("Couldn’t load background settings.");
      });
    return () => {
      active = false;
    };
  }, [reportError]);
  async function save(config: Preferences) {
    await invoke("save_background_config", { config });
    setSaved(config);
  }
  return { saved, save };
}
export type BackgroundPreferences = ReturnType<typeof useBackgroundPreferences>;

// Release rendered Markdown, galleries and decoded images outside the viewport.
// Preserve each row's height and keep media players, dialogs and open controls.
export function useReleasedPreviews(enabled: boolean) {
  const [heights, setHeights] = useState<Map<string, number>>();
  useEffect(() => {
    if (!enabled) return;
    function update() {
      if (!document.hidden) {
        setHeights(undefined);
        return;
      }
      const offscreen = new Map<string, number>();
      for (const row of document.querySelectorAll<HTMLElement>(
        ".feed > .post[data-post]",
      )) {
        const rect = row.getBoundingClientRect();
        if (rect.bottom > 0 && rect.top < window.innerHeight) continue;
        if (
          row.contains(document.activeElement) ||
          row.querySelector(
            'iframe, audio, video, [open], [aria-expanded="true"]',
          )
        )
          continue;
        offscreen.set(row.dataset.post!, rect.height);
      }
      setHeights(offscreen);
    }
    document.addEventListener("visibilitychange", update);
    update();
    return () => {
      document.removeEventListener("visibilitychange", update);
      setHeights(undefined);
    };
  }, [enabled]);
  return heights;
}

export function BackgroundSettings({
  preferences,
}: {
  preferences: BackgroundPreferences;
}) {
  const { saved, save } = preferences;
  const [draft, edit] = useState<Preferences>();
  const [error, setError] = useState(false);
  const [busy, setBusy] = useState(false);
  if (!saved) return null;
  const custom =
    saved.upload !== "default" ||
    saved.connections !== "default" ||
    saved.sync !== "default" ||
    saved.release_previews;
  return (
    <>
      <Button
        variant="secondary"
        aria-label="Background resources"
        data-tip="Background resources"
        onClick={() => {
          edit(saved);
          setError(false);
        }}
      >
        <Moon />
        <span>Background{custom ? " · Custom" : ""}</span>
      </Button>
      {draft && (
        <Sheet
          title="Background resources"
          close={() => {
            if (!busy) edit(undefined);
          }}
        >
          <section className="resource-panel">
            <p>
              Network limits apply when you switch away from MDT’s main window.
              Return to it to use your usual settings.
            </p>
            <div className="resource-presets">
              <Button
                variant="secondary"
                disabled={busy}
                onClick={() => edit(saver)}
              >
                <Leaf />
                Data saver
              </Button>
              <Button
                variant="ghost"
                disabled={busy}
                onClick={() => edit(defaults)}
              >
                Restore defaults
              </Button>
            </div>
            <label>
              Automatic sync
              <select
                value={draft.sync}
                disabled={busy}
                onChange={(e) =>
                  edit({
                    ...draft,
                    sync: e.target.value as Preferences["sync"],
                  })
                }
              >
                <option value="default">Default · about once a minute</option>
                <option value="five_minutes">Every 5 minutes</option>
                <option value="fifteen_minutes">Every 15 minutes</option>
                <option value="paused">Pause</option>
              </select>
              <small>
                Space out discovery and feed downloads. Checks already running
                can finish. Manual sync and imports still work.
              </small>
            </label>
            <label>
              Peer upload budget
              <select
                value={draft.upload}
                disabled={busy}
                onChange={(e) =>
                  edit({
                    ...draft,
                    upload: e.target.value as Preferences["upload"],
                  })
                }
              >
                <option value="default">Use sharing settings</option>
                <option value="light">1 MiB/min · 8 MiB burst</option>
                <option value="minimal">256 KiB/min · 1 MiB burst</option>
                <option value="paused">Pause uploads</option>
              </select>
              <small>
                Sets how fast the budget refills and how much can go out at
                once. Files larger than the burst must wait.
              </small>
            </label>
            <label>
              Incoming connections
              <select
                value={draft.connections}
                disabled={busy || draft.upload === "paused"}
                onChange={(e) =>
                  edit({
                    ...draft,
                    connections: e.target.value as Preferences["connections"],
                  })
                }
              >
                <option value="default">Use sharing settings</option>
                <option value="one">1 at a time</option>
                <option value="two">Up to 2</option>
                <option value="four">Up to 4</option>
              </select>
              <small>
                Fewer simultaneous uploads need fewer buffers in memory. Your
                normal sharing limits always take priority if lower.
              </small>
            </label>
            <label className="resource-toggle">
              <input
                type="checkbox"
                checked={draft.release_previews}
                disabled={busy}
                onChange={(e) =>
                  edit({ ...draft, release_previews: e.target.checked })
                }
              />
              Release offscreen feed previews
              <small>
                When the window is hidden, free up memory by unloading offscreen
                posts and images. They reload when you return. Audio, video and
                open embeds stay loaded.
              </small>
            </label>
            {error && (
              <p role="alert">
                Couldn’t save your changes. Your previous settings are still
                active.
              </p>
            )}
            <footer>
              <Button
                variant="ghost"
                disabled={busy}
                onClick={() => edit(undefined)}
              >
                Cancel
              </Button>
              <Button
                variant="primary"
                disabled={busy}
                onClick={async () => {
                  setBusy(true);
                  setError(false);
                  try {
                    await save(draft);
                    edit(undefined);
                  } catch {
                    setError(true);
                  } finally {
                    setBusy(false);
                  }
                }}
              >
                Save settings
              </Button>
            </footer>
          </section>
        </Sheet>
      )}
    </>
  );
}
