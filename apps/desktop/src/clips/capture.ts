import { invoke } from "@tauri-apps/api/core";

// Compose once on the host. Keep the live remote element audible, and
// route the mix only to the encoder to avoid local microphone feedback.
export function capture(
  id: string,
  videos: HTMLVideoElement[],
  failed: (message: string) => void,
) {
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = 720;
  const context = canvas.getContext("2d")!;
  const mixer = new AudioContext();
  const mix = mixer.createMediaStreamDestination();
  for (const video of videos)
    mixer.createMediaStreamSource(video.srcObject as MediaStream).connect(mix);
  function draw() {
    context.fillStyle = "black";
    context.fillRect(0, 0, 720, 720);
    videos.forEach((video, index) => {
      if (!video.videoWidth) return;
      const scale = Math.min(720 / video.videoWidth, 360 / video.videoHeight);
      const width = video.videoWidth * scale,
        height = video.videoHeight * scale;
      context.drawImage(
        video,
        (720 - width) / 2,
        360 * index + (360 - height) / 2,
        width,
        height,
      );
    });
  }
  const stream = canvas.captureStream(24);
  stream.addTrack(mix.stream.getAudioTracks()[0]);
  let recorder: MediaRecorder;
  try {
    recorder = new MediaRecorder(stream, { videoBitsPerSecond: 2000000 });
  } catch (error) {
    void mixer.close();
    throw error;
  }
  const interval = setInterval(draw, 1000 / 24);
  let writes = Promise.resolve(),
    error = "";
  let resolve!: () => void;
  const finished = new Promise<void>((done) => {
    resolve = done;
  });
  function release() {
    clearInterval(interval);
    stream.getTracks().forEach((track) => track.stop());
    void mixer.close();
  }
  function fail(reason: string) {
    if (error) return;
    error = reason;
    if (recorder.state !== "inactive") recorder.stop();
    failed(reason);
  }
  recorder.ondataavailable = ({ data }) => {
    if (!data.size || error) return;
    writes = writes
      .then(async () => {
        if (!error)
          await invoke<void>("clip_append", await data.arrayBuffer(), {
            headers: { "x-recording": id },
          });
      })
      .catch((e) => fail(String(e)));
  };
  recorder.onerror = () => fail("Recording interrupted");
  recorder.onstop = () => {
    release();
    resolve();
  };
  try {
    recorder.start(1000);
  } catch (e) {
    release();
    throw e;
  }
  void mixer.resume().catch((e) => fail(String(e)));
  const started = performance.now();
  return {
    elapsed: () => Math.round(performance.now() - started),
    async stop() {
      if (recorder.state !== "inactive") recorder.stop();
      await finished;
      await writes;
      if (error) throw Error(error);
    },
  };
}
