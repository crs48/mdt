import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type Invitation = {
  kind: "call" | "compose";
  token: string;
  origin: string;
};

export function parseInvite(raw: string): Invitation | undefined {
  // The capability stays in the fragment for both web and OS handoff.
  const match =
    /^(?:mdt:\/\/join\/|https:\/\/)([a-z0-9.-]+(?::[0-9]{1,5})?)\/#(call|compose)=([0-9a-f]{64})$/.exec(
      raw,
    );
  if (!match) return;
  try {
    const origin = new URL("https://" + match[1]).origin;
    return { kind: match[2] as Invitation["kind"], token: match[3], origin };
  } catch {
    return;
  }
}

export function watchInvites(open: (raw: string) => void, fail: () => void) {
  let disposed = false,
    received = false;
  const listener = listen<string[]>("deep-link://new-url", ({ payload }) => {
    received = true;
    if (!disposed && payload[0]) open(payload[0]);
  });
  void listener
    .then(async () => {
      const urls = await invoke<string[] | null>(
        "plugin:deep-link|get_current",
      );
      if (!disposed && !received && urls?.[0]) open(urls[0]);
    })
    .catch(() => {
      if (!disposed) fail();
    });
  return () => {
    disposed = true;
    void listener.then((stop) => stop()).catch(() => {});
  };
}

// A website can propose a follow. The reader confirms it inside MDT.
export function parseFollow(raw: string) {
  const match = /^mdt:\/\/follow\/([a-f0-9]{64})\?name=([^&#]+)$/.exec(raw);
  if (!match || raw.length > 512) return;
  const name = new URL(raw).searchParams.get("name")?.trim();
  if (
    !name ||
    /\p{C}/u.test(name) ||
    new TextEncoder().encode(name).length > 80
  )
    return;
  return { author: match[1], name };
}
