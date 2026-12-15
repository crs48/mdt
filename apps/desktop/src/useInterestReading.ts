import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

// A read means five uninterrupted seconds in a focused conversation or
// reading pane. Scrolling past a feed row never counts. The Store checks
// consent and public visibility again before accepting any ID.
export function useInterestReading(author?: string, id?: string) {
  const [enabledFor, setEnabledFor] = useState<string>();
  useEffect(() => {
    if (!author) return;
    let current = true;
    const changed = (event: Event) => {
      current = false;
      setEnabledFor(
        (event as CustomEvent).detail === true ? author : undefined,
      );
    };
    window.addEventListener("mdt-interest-tracking", changed);
    void invoke<boolean>("interest_read_enabled")
      .then((yes) => {
        if (current) setEnabledFor(yes === true ? author : undefined);
      })
      .catch(() => {
        if (current) setEnabledFor(undefined);
      });
    return () => {
      current = false;
      window.removeEventListener("mdt-interest-tracking", changed);
    };
  }, [author]);

  useEffect(() => {
    if (!author || enabledFor !== author || !id) return;
    let timer: number | undefined;
    let recorded = false;
    const active = () => !document.hidden && document.hasFocus();
    const reset = () => {
      window.clearTimeout(timer);
      if (recorded || !active()) return;
      timer = window.setTimeout(() => {
        if (!active()) return;
        recorded = true;
        void invoke("record_interest_read", { id }).catch(() => {
          // Optional activity recording must never interrupt reading.
        });
      }, 5000);
    };
    reset();
    window.addEventListener("focus", reset);
    window.addEventListener("blur", reset);
    document.addEventListener("visibilitychange", reset);
    return () => {
      window.clearTimeout(timer);
      window.removeEventListener("focus", reset);
      window.removeEventListener("blur", reset);
      document.removeEventListener("visibilitychange", reset);
    };
  }, [author, enabledFor, id]);
}
