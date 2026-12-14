import { invoke, isTauri } from "@tauri-apps/api/core";

const hex = (data: Uint8Array) =>
  Array.from(data, (b) => b.toString(16).padStart(2, "0")).join("");
const random = () => crypto.getRandomValues(new Uint8Array(32));

type Relay = { events: string[]; base?: string };
type Hooks = {
  invite: (url: string) => void;
  connected: (channel: RTCDataChannel) => void;
  remote: (stream: MediaStream) => void;
  ended: (message: string) => void;
};

// The tracker stores only encrypted offer/answer envelopes. Once paired,
// controls, media and review transfers travel over the peer connection.
export async function connect(
  local: MediaStream,
  token: string | undefined,
  signal: AbortSignal,
  hooks: Hooks,
) {
  if (token !== undefined && !/^[a-f0-9]{64}$/.test(token))
    throw Error("Invalid call invitation");
  const secret = token
    ? Uint8Array.from(token.match(/../g)!, (x) => parseInt(x, 16))
    : random();
  const room = hex(
    new Uint8Array(await crypto.subtle.digest("SHA-256", secret)),
  );
  const key = await crypto.subtle.importKey("raw", secret, "AES-GCM", false, [
    "encrypt",
    "decrypt",
  ]);
  const owner = token ? "" : hex(random());
  signal.throwIfAborted();
  const peer = new RTCPeerConnection({
    iceServers: [{ urls: "stun:stun.l.google.com:19302" }],
  });
  let created = false;
  async function exchange(action: string, event = "") {
    // The host already has the offer. Avoid downloading it on every poll.
    const after = owner && action === "sync" ? 1 : 0;
    const request = { room, owner, action, event, after };
    if (owner || isTauri()) return invoke<Relay>("draft_exchange", { request });
    const res = await fetch("/v1/drafts", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(request),
      signal,
    });
    if (!res.ok) throw Error("This call is closed or unavailable");
    return (await res.json()) as Relay;
  }
  function closeRoom() {
    if (created) {
      created = false;
      void exchange("close").catch(() => {});
    }
  }
  signal.addEventListener(
    "abort",
    () => {
      peer.close();
      closeRoom();
    },
    { once: true },
  );
  const incoming = new MediaStream();
  let lostTimer: number | undefined;
  let paired = false;
  const failed = () => {
    if (!signal.aborted)
      hooks.ended(
        paired
          ? "Connection lost. Start a new call to reconnect."
          : "Couldn’t connect directly. Try a different network and a fresh invite.",
      );
  };
  peer.ontrack = (e) => {
    if (signal.aborted) return;
    incoming.addTrack(e.track);
    hooks.remote(incoming);
  };
  peer.onconnectionstatechange = () => {
    if (signal.aborted) return;
    clearTimeout(lostTimer);
    if (peer.connectionState === "failed") failed();
    // A brief Wi-Fi handoff can recover without renegotiation.
    else if (peer.connectionState === "disconnected")
      lostTimer = window.setTimeout(failed, 8000);
  };
  let deadline = window.setTimeout(
    () => hooks.ended("Invite expired. Create a fresh link to try again."),
    180000,
  );
  signal.addEventListener(
    "abort",
    () => {
      clearTimeout(lostTimer);
      clearTimeout(deadline);
    },
    { once: true },
  );
  function pairing() {
    if (paired || signal.aborted) return;
    clearTimeout(deadline);
    deadline = window.setTimeout(failed, 30000);
  }
  function attach(channel: RTCDataChannel) {
    channel.binaryType = "arraybuffer";
    channel.onclose = () => {
      if (!signal.aborted) hooks.ended("Call ended");
    };
    const opened = () => {
      if (paired || signal.aborted) return;
      paired = true;
      clearTimeout(deadline);
      closeRoom();
      hooks.connected(channel);
    };
    // Some browsers deliver the guest's datachannel event after opening.
    channel.onopen = opened;
    if (channel.readyState === "open") opened();
  }
  for (const track of local.getTracks()) peer.addTrack(track, local);
  if (owner) attach(peer.createDataChannel("clips"));
  else peer.ondatachannel = (e) => attach(e.channel);

  async function publish() {
    const description = owner
      ? await peer.createOffer()
      : await peer.createAnswer();
    await peer.setLocalDescription(description);
    // Gather candidates in one envelope so the invite works with a single exchange.
    for (let i = 0; i < 80 && peer.iceGatheringState !== "complete"; i++) {
      // One public candidate is enough. A slow interface can otherwise hold
      // up the invitation even though the useful candidates are available.
      if (peer.localDescription?.sdp?.includes(" typ srflx ")) break;
      await new Promise((resolve) => setTimeout(resolve, 100));
      signal.throwIfAborted();
    }
    // Sending an SDP without a route leaves both people waiting indefinitely.
    if (!peer.localDescription?.sdp?.includes("a=candidate:"))
      throw Error(
        "No network route for this call. Check your firewall or switch networks and try again.",
      );
    const iv = random().slice(0, 12);
    const data = new TextEncoder().encode(
      JSON.stringify(peer.localDescription),
    );
    const cipher = await crypto.subtle.encrypt(
      { name: "AES-GCM", iv },
      key,
      data,
    );
    const event = btoa(String.fromCharCode(...iv, ...new Uint8Array(cipher)));
    signal.throwIfAborted();
    const reply = await exchange(owner ? "create" : "sync", event);
    created = !!owner;
    if (signal.aborted) closeRoom();
    signal.throwIfAborted();
    if (!owner && reply.events[1] !== event) throw Error("Invite already used");
    return reply;
  }
  async function receive(event: string) {
    const packed = Uint8Array.from(atob(event), (c) => c.charCodeAt(0));
    const data = await crypto.subtle.decrypt(
      { name: "AES-GCM", iv: packed.slice(0, 12) },
      key,
      packed.slice(12),
    );
    const description = JSON.parse(new TextDecoder().decode(data));
    if (description.type !== (owner ? "answer" : "offer"))
      throw Error("Invalid call response");
    await peer.setRemoteDescription(description);
  }
  if (owner) {
    const { base } = await publish();
    if (!base?.startsWith("https://"))
      throw Error("Configure an HTTPS tracker to invite a guest");
    hooks.invite(base + "/#call=" + hex(secret));
    let failures = 0;
    while (!signal.aborted) {
      await new Promise((resolve) => setTimeout(resolve, 900));
      signal.throwIfAborted();
      let reply: Relay;
      try {
        reply = await exchange("sync");
        failures = 0;
      } catch (error) {
        if (++failures >= 3) throw error;
        continue;
      }
      signal.throwIfAborted();
      if (reply.events[0]) {
        pairing();
        await receive(reply.events[0]);
        break;
      }
    }
  } else {
    const { events } = await exchange("sync");
    if (events.length !== 1) throw Error("Invite already used");
    pairing();
    await receive(events[0]);
    await publish();
  }
}

export async function sendPreview(
  channel: RTCDataChannel,
  revision: number,
  data: ArrayBuffer,
) {
  channel.send(
    JSON.stringify({ type: "preview", revision, size: data.byteLength }),
  );
  for (let i = 0; i < data.byteLength; i += 16384) {
    while (channel.bufferedAmount > 512 * 1024) {
      if (channel.readyState !== "open") throw Error("Transfer interrupted");
      await new Promise((resolve) => setTimeout(resolve, 25));
    }
    channel.send(data.slice(i, i + 16384));
  }
}
