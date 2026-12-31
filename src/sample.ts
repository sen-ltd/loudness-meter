/** A made-up radio show: loud jingle, quiet "speech", loud jingle. Always the same samples. */
export function sample(): { rate: number; channels: Float32Array[] } {
  const rate = 48000;
  const total = 46 * rate;
  const left = new Float32Array(total);
  const right = new Float32Array(total);
  let seed = 20270101;
  const rnd = () => {
    seed ^= seed << 13;
    seed ^= seed >>> 17;
    seed ^= seed << 5;
    return (seed >>> 0) / 2 ** 32;
  };

  const note = (at: number, sec: number, midi: number, level: number, pan: number) => {
    const f = 440 * 2 ** ((midi - 69) / 12);
    const n = Math.floor(sec * rate);
    const start = Math.floor(at * rate);
    for (let i = 0; i < n && start + i < total; i++) {
      const t = i / rate;
      const env = Math.min(1, t / 0.005) * Math.exp(-2.2 * t) * Math.min(1, (n - i) / 2400);
      const w = 2 * Math.PI * f * t;
      const y = level * env * (Math.sin(w) + 0.45 * Math.sin(2 * w) + 0.2 * Math.sin(3 * w));
      left[start + i] += y * (1 - pan);
      right[start + i] += y * pan;
    }
  };
  const jingle = (at: number, bars: number) => {
    const chords = [[48, 64, 67, 71], [45, 60, 64, 67], [41, 57, 60, 64], [43, 59, 62, 65]];
    for (let b = 0; b < bars; b++) {
      const c = chords[b % 4];
      for (let k = 0; k < 8; k++) note(at + b * 2 + k * 0.25, 1, c[1 + (k % 3)] + (k > 3 ? 12 : 0), 0.24, 0.3 + 0.05 * k);
      note(at + b * 2, 2, c[0], 0.45, 0.5);
      note(at + b * 2 + 1, 1, c[0], 0.4, 0.5);
    }
  };

  // Voice: a pulse train through two formants, in syllables with pauses.
  const voice = (from: number, to: number) => {
    let t = from;
    while (t < to) {
      const syllables = 5 + Math.floor(rnd() * 9);
      const loud = 0.07 + 0.05 * rnd();
      for (let s = 0; s < syllables && t < to; s++) {
        const sec = 0.11 + 0.09 * rnd();
        const pitch = 125 * (1.15 - (0.3 * s) / syllables) * (0.95 + 0.1 * rnd());
        const f1 = 300 + 500 * rnd();
        const f2 = 900 + 1300 * rnd();
        const start = Math.floor(t * rate);
        const n = Math.floor(sec * rate);
        for (let i = 0; i < n; i++) {
          const x = (i / rate) * pitch;
          const u = (x % 1) / pitch;
          const pulse = Math.exp(-u * 260) * (Math.sin(2 * Math.PI * f1 * u) + 0.6 * Math.sin(2 * Math.PI * f2 * u));
          const y = loud * Math.sin((Math.PI * i) / n) ** 0.6 * pulse;
          left[start + i] += y;
          right[start + i] += y;
        }
        t += sec;
      }
      t += 0.25 + 0.5 * rnd();
    }
  };

  jingle(0, 4);
  voice(8.6, 37);
  jingle(37.5, 4);
  return { rate, channels: [left, right] };
}
