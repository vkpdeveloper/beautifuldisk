// The app's sounds, made the same way as src/sound.rs: a short pitched tick,
// the same tick backwards, and a whoosh of filtered noise sweeping down.
// Browsers only allow sound after a click or key press, so nothing plays
// before the first one.

const KEY = "sound";
const listeners = new Set<() => void>();
let on = true;
let loaded = false;
let ctx: AudioContext | undefined;

function load() {
  if (loaded || typeof window === "undefined") return;
  loaded = true;
  try {
    on = localStorage.getItem(KEY) !== "off";
  } catch {
    // Private windows can block storage; sound just stays on.
  }
}

export function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function soundOn() {
  load();
  return on;
}

export function setSound(next: boolean) {
  on = next;
  try {
    localStorage.setItem(KEY, next ? "on" : "off");
  } catch {}
  listeners.forEach((listener) => listener());
}

/** Call from a click or key press: starts audio if the browser was holding it. */
export function unlock() {
  ctx ??= new AudioContext();
  if (ctx.state === "suspended") void ctx.resume();
}

function play(seconds: number, sample: (t: number, rate: number) => number, reversed = false) {
  if (!soundOn() || ctx?.state !== "running") return;
  const rate = ctx.sampleRate;
  const buffer = ctx.createBuffer(1, Math.floor(rate * seconds), rate);
  const data = buffer.getChannelData(0);
  for (let i = 0; i < data.length; i++) data[i] = sample(i / rate, rate);
  if (reversed) data.reverse();
  const source = ctx.createBufferSource();
  source.buffer = buffer;
  source.connect(ctx.destination);
  source.start();
}

/** A short click, pitched by `pitch` (0 low to 1 high). */
export function tick(pitch = 0.5, reversed = false) {
  const freq = 1500 + pitch * 1400 + Math.random() * 180;
  play(
    0.03,
    (t) => {
      const tone = Math.sin(2 * Math.PI * freq * t) * Math.exp(-t / 0.004);
      const click = (Math.random() * 2 - 1) * Math.exp(-t / 0.0007);
      // Twice the app's level: laptop speakers in a browser tab are quieter.
      return 2 * (0.05 * tone + 0.025 * click);
    },
    reversed,
  );
}

/** Filtered noise that sweeps down, like air rushing out. */
export function whoosh() {
  let low = 0;
  play(0.5, (t, rate) => {
    const cutoff = 300 + 3200 * Math.exp(-t / 0.12);
    const a = 1 - Math.exp((-2 * Math.PI * cutoff) / rate);
    low += a * (Math.random() * 2 - 1 - low);
    const envelope = Math.min(t / 0.02, 1) * Math.exp(-t / 0.14);
    return 0.4 * low * envelope;
  });
}
