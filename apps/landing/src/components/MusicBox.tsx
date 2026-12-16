import { useEffect, useRef, useState } from 'react';

// A tiny original clip synthesized on click, with no downloaded media.
const notes = [76, 79, 83, 86, 76, 79, 83, 86, 88, 83, 79, 76];
export default function MusicBox() {
  const playback = useRef<AudioContext | null>(null);
  const [playing, setPlaying] = useState(false);
  const [failed, setFailed] = useState(false);

  function stop() {
    const ctx = playback.current;
    playback.current = null;
    if (ctx) void ctx.close();
    setPlaying(false);
  }

  useEffect(
    () => () => {
      const ctx = playback.current;
      playback.current = null;
      if (ctx) void ctx.close();
    },
    [],
  );

  async function toggle() {
    if (playback.current) return stop();
    try {
      const ctx = new AudioContext();
      playback.current = ctx;
      await ctx.resume();
      if (playback.current !== ctx) return;
      setPlaying(true);
      notes.forEach((pitch, i) => {
        const start = ctx.currentTime + i * 0.38;
        const tone = ctx.createOscillator();
        const volume = ctx.createGain();
        tone.frequency.value = 440 * 2 ** ((pitch - 69) / 12);
        volume.gain.setValueAtTime(0, start);
        volume.gain.linearRampToValueAtTime(0.095, start + 0.012);
        volume.gain.exponentialRampToValueAtTime(0.0001, start + 1.75);
        tone.connect(volume).connect(ctx.destination);
        if (i === notes.length - 1)
          tone.onended = () => {
            if (playback.current === ctx) stop();
          };
        tone.start(start);
        tone.stop(start + 1.8);
      });
    } catch {
      stop();
      setFailed(true);
    }
  }

  return (
    <button
      type="button"
      className="music-box"
      onClick={toggle}
      disabled={failed}
      aria-label={playing ? 'Stop music box' : 'Play music box'}
    >
      <svg aria-hidden="true" viewBox="0 0 16 16" width="14" height="14" fill="currentColor">
        <path d={playing ? 'M3 3h10v10H3z' : 'M4 2l10 6-10 6z'} />
      </svg>
      {failed ? (
        'Audio unavailable'
      ) : (
        <>
          <span className={playing ? 'listening' : ''} aria-hidden="true">
            {notes.flatMap((n, i) =>
              [0, 1, 2].map(j => <i key={i * 3 + j} style={{ height: 4 + ((n - 72) * (3 - j)) / 3 }} />),
            )}
          </span>
          0:06
        </>
      )}
    </button>
  );
}
