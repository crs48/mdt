import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";

export type Bytes = { uploaded_bytes: number; downloaded_bytes: number };
export type Traffic = Bytes & {
  ratio: number | null;
  selection_ratio_milli: number;
  checkpoint_error: string | null;
};

export type SeedingStatus = {
  config: {
    mode: "auto" | "off" | "light" | "plugged" | "full";
    network: "unknown" | "metered" | "unmetered";
  };
  power: "external" | "battery" | "unknown";
  mobile: boolean;
  paused_reason: string | null;
  limits: {
    connections: number;
    burst_bytes: number;
    bytes_per_minute: number;
    requests_per_minute: number;
    session_bytes: number;
  };
  remaining_burst_bytes: number;
};

export type Transfer = {
  id: number;
  peer: string;
  direction: "upload" | "download";
  kind: "posts" | "media" | "proofs";
  content: {
    author: string | null;
    filename: string | null;
    mime: string | null;
    excerpt: string | null;
    count: number;
  } | null;
  state: "active" | "complete" | "interrupted";
  bytes: number;
  total_bytes: number | null;
  elapsed_ms: number;
  age_ms: number;
};

export type Activity = Bytes & {
  uptime_ms: number;
  active_peers: number;
  history: Bytes[];
  transfers: Transfer[];
};

type Snapshot = { traffic: Traffic } & (
  | { activity: Activity; seeding: SeedingStatus }
  | { activity: null; seeding: null }
);

const numeric = new Intl.NumberFormat(undefined, { maximumFractionDigits: 1 });
const ratioFormat = new Intl.NumberFormat(undefined, {
  minimumFractionDigits: 2,
  maximumFractionDigits: 2,
});
export function size(bytes: number) {
  const units = ["B", "KiB", "MiB", "GiB", "TiB", "PiB", "EiB"];
  const index = Math.min(
    units.length - 1,
    Math.floor(Math.log2(Math.max(1, bytes)) / 10),
  );
  return `${numeric.format(bytes / 1024 ** index)} ${units[index]}`;
}
export function ratio(value: number | null) {
  if (value === null) return "—";
  if (value > 0 && value < 0.01) return "<0.01";
  if (value >= 10000) return value.toExponential(1);
  return ratioFormat.format(value);
}

export function duration(ms: number) {
  const seconds = Math.floor(ms / 1000);
  if (seconds >= 3600)
    return `${Math.floor(seconds / 3600)}h ${Math.floor(seconds / 60) % 60}m`;
  if (seconds >= 60) return `${Math.floor(seconds / 60)}m ${seconds % 60}s`;
  return `${seconds}s`;
}

export function useTransfers(frozen: boolean) {
  const [snapshot, setSnapshot] = useState<Snapshot>();
  const [stale, setStale] = useState(false);
  useEffect(() => {
    if (frozen) return;
    let active = true;
    let pending = false;
    let includeSaved = true;
    async function update() {
      if (pending || document.hidden) return;
      pending = true;
      try {
        const next = await invoke<Snapshot | null>("transfer_snapshot", {
          includeSaved,
        });
        if (!active) return;
        // A null response means we're still in local mode. Keep the checkpoint.
        if (next) setSnapshot(next);
        includeSaved = false;
        setStale(false);
      } catch {
        if (active) setStale(true);
      } finally {
        pending = false;
      }
    }
    void update();
    const timer = window.setInterval(update, 1000);
    document.addEventListener("visibilitychange", update);
    return () => {
      active = false;
      clearInterval(timer);
      document.removeEventListener("visibilitychange", update);
    };
  }, [frozen]);
  return { snapshot, stale };
}
