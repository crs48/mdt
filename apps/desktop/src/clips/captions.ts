import { invoke } from "@tauri-apps/api/core";

export type Caption = {
  speaker: "host" | "guest";
  start: number;
  end: number;
  text: string;
};

export function checkCaptions() {
  return invoke<void>("caption_check");
}

// Prefer sentence breaks. Bound latency during sustained speech and skip
// stretches of silence. Keep a short lead-in to preserve initial consonants.
function segment(
  speaker: Caption["speaker"],
  emit: (line: Omit<Caption, "text">, data: ArrayBuffer) => void,
) {
  let chunks: Int16Array[] = [];
  let quiet = 0,
    voiced = 0,
    end = 0;

  function flush() {
    if (voiced >= 3) {
      const pcm = new Int16Array(chunks.length * 512);
      chunks.forEach((packet, i) => pcm.set(packet, i * 512));
      emit(
        { speaker, start: Math.max(0, end - chunks.length * 32), end },
        pcm.buffer,
      );
    }
    chunks = [];
    voiced = quiet = 0;
  }

  function add({ frame, pcm }: { frame: number; pcm: Int16Array }) {
    end = Math.round(frame / 16);
    let energy = 0;
    for (const sample of pcm) energy += sample * sample;
    if (energy / pcm.length > 100 ** 2) {
      voiced++;
      quiet = 0;
    } else {
      quiet++;
    }
    chunks.push(pcm);
    if (!voiced && chunks.length > 6) chunks.shift();
    if (chunks.length >= 156 || (voiced && quiet >= 14)) flush();
  }
  return { add, flush };
}

// Call only with both participants' consent. Neither call track is stopped here.
export function startCaptions(
  streams: MediaStream[],
  receive: (line: Caption) => void,
  failed: (reason: string) => void,
) {
  let context: AudioContext | undefined;
  let stopped = false,
    broken = false,
    pending = 0;
  let writes = Promise.resolve();
  const nodes: AudioWorkletNode[] = [];

  function fail(reason: unknown) {
    if (broken) return;
    broken = true;
    failed(String(reason));
    void stop();
  }

  function enqueue(line: Omit<Caption, "text">, data: ArrayBuffer) {
    if (broken) return;
    if (pending >= 12)
      return fail("This device cannot keep up with live transcription.");
    pending++;
    writes = writes
      .then(async () => {
        if (broken) return;
        const text = await invoke<string>("caption_chunk", data);
        if (text.trim()) receive({ ...line, text });
      })
      .catch(fail)
      .finally(() => {
        pending--;
      });
  }

  const channels = [segment("host", enqueue), segment("guest", enqueue)];
  async function start() {
    const ctx = (context = new AudioContext({ sampleRate: 16000 }));
    await ctx.resume();
    let worklet = false;
    try {
      await ctx.audioWorklet.addModule(
        new URL("./pcm.js?no-inline", import.meta.url),
      );
      worklet = true;
    } catch {
      // Some native WebViews cannot load worklet modules over a custom protocol.
    }
    if (stopped) return;
    channels.forEach((channel, i) => {
      if (!worklet) {
        const node = ctx.createScriptProcessor(512, 1, 1);
        node.onaudioprocess = (event) => {
          if (stopped) return;
          const pcm = Int16Array.from(
            event.inputBuffer.getChannelData(0),
            (v) => Math.max(-32768, Math.min(32767, v * 32768)),
          );
          channel.add({ frame: ctx.currentTime * 16000, pcm });
        };
        ctx.createMediaStreamSource(streams[i]).connect(node);
        node.connect(ctx.destination); // Leave the output buffer silent.
        return;
      }
      const node = new AudioWorkletNode(ctx, "mdt-caption-audio", {
        numberOfOutputs: 0,
        channelCount: 1,
        channelCountMode: "explicit",
      });
      nodes.push(node);
      node.port.onmessage = ({ data }) => {
        if (!stopped) channel.add(data);
      };
      node.onprocessorerror = () => fail("Caption audio stopped.");
      ctx.createMediaStreamSource(streams[i]).connect(node);
    });
  }
  function stop() {
    if (!stopped) {
      stopped = true;
      nodes.forEach((node) => node.port.close());
      void context?.close().catch(() => {});
      channels.forEach((channel) => channel.flush());
      writes = writes
        .then(async () => {
          await invoke("caption_chunk", new ArrayBuffer(0));
        })
        .catch(fail);
    }
    return writes;
  }
  void start().catch((e) => {
    if (!stopped) fail(e);
  });
  return { stop };
}
