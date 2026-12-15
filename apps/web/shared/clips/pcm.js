// Loaded as an AudioWorklet module in the 16 kHz host audio context.
// Each message carries 32 ms of mono PCM, with no output to the speakers.
class CaptionAudio extends AudioWorkletProcessor {
  constructor() {
    super();
    this.buffer = new Int16Array(512);
    this.length = 0;
  }
  process(inputs) {
    const mono = inputs[0][0];
    if (!mono) return true;
    for (let i = 0; i < mono.length; i++) {
      this.buffer[this.length++] = Math.max(
        -32768,
        Math.min(32767, mono[i] * 32768),
      );
      if (this.length === this.buffer.length) {
        this.port.postMessage({
          frame: currentFrame + i + 1,
          pcm: this.buffer,
        });
        this.length = 0;
      }
    }
    return true;
  }
}
registerProcessor("mdt-caption-audio", CaptionAudio);
