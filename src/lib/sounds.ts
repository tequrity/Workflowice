// Notification and reminder sounds: built-in melodies are synthesized (no files), or the user's own file. "Theme sound"
// is the default choice: a style may have its own sounds (Cathedral, Heraldic, Grimoire, Ice Citadel, Winter Forest,
// Demon Hunter);
// the other styles play the shared defaults.
import { fileUrl } from "../api";

export const SOUND_PRESETS = [
  "theme",
  "chime",
  "soft",
  "double",
  "bell",
  "cathedralBells",
  "clockTower",
  "organ",
  "crystalChime",
  "celesta",
  "pocketWatch",
  "singingBowl",
  "quillChime",
  "pageChoir",
  "waxSeal",
  "crackedGong",
  "iceBells",
  "auroraPad",
  "iceHorn",
  "icePick",
  "iceGroan",
  "winterWind",
  "snowBell",
  "winterChime",
  "bladeDraw",
  "huntBell",
  "nightChant",
  "huntTriumph",
  "none",
] as const;
/** What the sound is for: notification (countdown), "agent is waiting for you", reminder. */
export type SoundRole = "notify" | "agent" | "reminder";

/** Shared defaults, used as the "theme sound" of styles without their own sounds. */
const CLASSIC: Record<SoundRole, string> = { notify: "double", agent: "soft", reminder: "chime" };
/** Styles' own sounds. */
const THEME_SOUNDS: Record<string, Record<SoundRole, string>> = {
  cathedral: { notify: "cathedralBells", agent: "organ", reminder: "clockTower" },
  heraldic: { notify: "crystalChime", agent: "celesta", reminder: "pocketWatch" },
  grimoire: { notify: "singingBowl", agent: "pageChoir", reminder: "quillChime" },
  citadel: { notify: "iceBells", agent: "auroraPad", reminder: "iceHorn" },
  winter: { notify: "winterWind", agent: "winterChime", reminder: "snowBell" },
  hunter: { notify: "bladeDraw", agent: "nightChant", reminder: "huntBell" },
};

/** Value from settings: unset means "theme sound"; an explicit user choice is kept as is. */
export function soundSetting(v: unknown): string {
  return typeof v === "string" && v ? v : "theme";
}

/** What exactly to play: "theme sound" resolves by style and role, everything else as is. */
export function resolveSound(sound: string, role: SoundRole, style: string | undefined): string {
  if (sound !== "theme") return sound;
  return THEME_SOUNDS[style ?? ""]?.[role] ?? CLASSIC[role];
}

const TUNES: Record<string, [number, number, number][]> = {
  // [frequency Hz, start s, duration s]
  chime: [
    [880, 0, 0.35],
    [1318.5, 0.12, 0.5],
  ],
  soft: [
    [523.25, 0, 0.6],
    [659.25, 0.18, 0.7],
  ],
  double: [
    [988, 0, 0.16],
    [988, 0.22, 0.16],
  ],
  bell: [
    [659.25, 0, 1.2],
    [1318.5, 0, 0.9],
    [1975.5, 0, 0.5],
  ],
};
const CATHEDRAL = new Set(["cathedralBells", "clockTower", "organ"]);
const HERALDIC = new Set(["crystalChime", "celesta", "pocketWatch"]);
const GRIMOIRE = new Set(["singingBowl", "quillChime", "pageChoir", "waxSeal", "crackedGong"]);
const CITADEL = new Set(["iceBells", "auroraPad", "iceHorn", "icePick", "iceGroan"]);
const WINTER = new Set(["winterWind", "snowBell", "winterChime"]);
const HUNTER = new Set(["bladeDraw", "huntBell", "nightChant", "huntTriumph"]);

let ctx: AudioContext | null = null;

/** Play a sound. `role` and `style` are only needed for "theme sound"; the style defaults to the window's current style. */
export async function playSound(
  sound: string,
  volume = 0.7,
  role: SoundRole = "notify",
  style?: string,
): Promise<void> {
  const v = Math.min(1, Math.max(0, volume));
  const id = resolveSound(
    sound,
    role,
    style ?? (typeof document !== "undefined" ? document.documentElement.dataset.style : undefined),
  );
  if (!id || id === "none" || v === 0) return;
  try {
    if (id.startsWith("custom:")) {
      const a = new Audio(fileUrl(id.slice(7)));
      a.volume = v;
      await a.play();
      return;
    }
    ctx ??= new AudioContext();
    if (ctx.state === "suspended") await ctx.resume();
    if (CATHEDRAL.has(id)) {
      cathedral(ctx, id, v);
      return;
    }
    if (HERALDIC.has(id)) {
      heraldic(ctx, id, v);
      return;
    }
    if (GRIMOIRE.has(id)) {
      grimoire(ctx, id, v);
      return;
    }
    if (HUNTER.has(id)) {
      hunter(ctx, id, v);
      return;
    }
    if (CITADEL.has(id)) {
      citadel(ctx, id, v);
      return;
    }
    if (WINTER.has(id)) {
      winter(ctx, id, v, winterTone(document.documentElement.dataset.mood));
      return;
    }
    const tune = TUNES[id] ?? TUNES.chime;
    const t0 = ctx.currentTime + 0.02;
    for (const [freq, start, dur] of tune) {
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.type = "sine";
      osc.frequency.value = freq;
      gain.gain.setValueAtTime(0, t0 + start);
      gain.gain.linearRampToValueAtTime(0.25 * v, t0 + start + 0.02);
      gain.gain.exponentialRampToValueAtTime(0.0001, t0 + start + dur);
      osc.connect(gain).connect(ctx.destination);
      osc.start(t0 + start);
      osc.stop(t0 + start + dur + 0.05);
    }
  } catch {
    // Sound is not essential: if the system refuses to play it, stay silent.
  }
}

// ── Cathedral: bells, organ, tower clock ────────────────────────────────────────────────────────────────
// Everything is synthesized: a bell is a set of real bell overtones with slight beating, the echo is a generated
// stone-hall response (convolution); volume is moderate and goes through a compressor so strikes are not harsh.

type Bus = { dry: GainNode; rev: ConvolverNode };
let reverb: { ac: AudioContext; buf: AudioBuffer } | null = null;

/** Hall response: noise decaying over `sec` seconds, with the first 25 ms silent (distance to the walls). */
function impulse(ac: AudioContext, sec: number, decay: number): AudioBuffer {
  if (reverb?.ac === ac) return reverb.buf;
  const sr = ac.sampleRate,
    len = Math.floor(sr * sec),
    b = ac.createBuffer(2, len, sr);
  for (let c = 0; c < 2; c++) {
    const d = b.getChannelData(c);
    let lp = 0;
    for (let i = 0; i < len; i++) {
      const t = i / len,
        k = 0.35 + 0.5 * t;
      lp = lp * k + (Math.random() * 2 - 1) * (1 - k);
      d[i] = i < sr * 0.025 ? 0 : lp * 2.2 * Math.pow(1 - t, decay);
    }
  }
  reverb = { ac, buf: b };
  return b;
}

function bus(ac: AudioContext, v: number): Bus {
  const master = ac.createGain();
  master.gain.value = 0.5 * v;
  const comp = ac.createDynamicsCompressor();
  comp.threshold.value = -20;
  comp.ratio.value = 3;
  master.connect(comp);
  comp.connect(ac.destination);
  const rev = ac.createConvolver();
  rev.buffer = impulse(ac, 4.5, 2.4);
  const wet = ac.createGain();
  wet.gain.value = 0.55;
  rev.connect(wet);
  wet.connect(master);
  const dry = ac.createGain();
  dry.gain.value = 0.6;
  dry.connect(master);
  return { dry, rev };
}

function out(ac: AudioContext, b: Bus, node: AudioNode, dryAmt = 1) {
  const g = ac.createGain();
  g.gain.value = dryAmt;
  node.connect(g);
  g.connect(b.dry);
  node.connect(b.rev);
}

function noise(ac: AudioContext, b: Bus, t: number, dur: number, freq: number, vol: number, q = 4) {
  const n = Math.floor(ac.sampleRate * dur) + 1,
    buf = ac.createBuffer(1, n, ac.sampleRate),
    d = buf.getChannelData(0);
  for (let i = 0; i < n; i++) d[i] = (Math.random() * 2 - 1) * Math.pow(1 - i / n, 2);
  const s = ac.createBufferSource(),
    f = ac.createBiquadFilter(),
    g = ac.createGain();
  s.buffer = buf;
  f.type = "bandpass";
  f.frequency.value = freq;
  f.Q.value = q;
  g.gain.value = vol;
  s.connect(f);
  f.connect(g);
  out(ac, b, g, 1);
  s.start(t);
}

/** Bell strike: overtones 0.5 / 1 / 1.2 / 1.5 / 2 / 2.5 / 3 / 4.2 of the fundamental, each a pair of slightly detuned
 *  sines (beating), plus a short clapper-strike noise. `muffle` dampens it (low-pass filter). */
function bell(ac: AudioContext, b: Bus, t: number, f: number, vol: number, len: number, muffle?: number) {
  const g = ac.createGain();
  g.gain.value = vol;
  if (muffle) {
    const lp = ac.createBiquadFilter();
    lp.type = "lowpass";
    lp.frequency.value = muffle;
    g.connect(lp);
    out(ac, b, lp, 0.7);
  } else out(ac, b, g, 0.8);
  const parts = [
    [0.5, 0.9, 1],
    [1, 0.8, 0.8],
    [1.2, 0.55, 0.62],
    [1.5, 0.3, 0.5],
    [2, 0.45, 0.42],
    [2.5, 0.18, 0.3],
    [3, 0.14, 0.24],
    [4.2, 0.09, 0.16],
  ];
  parts.forEach(([ratio, amp, share], i) => {
    for (const s of [-1, 1]) {
      const o = ac.createOscillator(),
        e = ac.createGain(),
        dur = len * share;
      o.type = "sine";
      o.frequency.value = f * ratio * (1 + s * 0.0009 * (i + 1));
      e.gain.setValueAtTime(0.0001, t);
      e.gain.exponentialRampToValueAtTime(amp * 0.5, t + 0.006);
      e.gain.exponentialRampToValueAtTime(0.0001, t + dur);
      o.connect(e);
      e.connect(g);
      o.start(t);
      o.stop(t + dur + 0.1);
    }
  });
  noise(ac, b, t, 0.025, f * 4, vol * 0.25, 3);
}

/** Quiet drone under the bells. */
function drone(ac: AudioContext, b: Bus, t: number, f: number, dur: number, vol: number) {
  const g = ac.createGain();
  g.gain.setValueAtTime(0.0001, t);
  g.gain.exponentialRampToValueAtTime(vol, t + 1.2);
  g.gain.exponentialRampToValueAtTime(0.0001, t + dur);
  out(ac, b, g, 0.6);
  [1, 1.003, 2].forEach((r, i) => {
    const o = ac.createOscillator(),
      e = ac.createGain();
    o.type = "sine";
    o.frequency.value = f * r;
    e.gain.value = i === 2 ? 0.25 : 0.5;
    o.connect(e);
    e.connect(g);
    o.start(t);
    o.stop(t + dur + 0.1);
  });
}

/** Wind in the vault: filtered noise that slowly swells and fades. */
function wind(ac: AudioContext, b: Bus, t: number, dur: number, vol: number) {
  const n = Math.floor(ac.sampleRate * dur),
    buf = ac.createBuffer(1, n, ac.sampleRate),
    d = buf.getChannelData(0);
  let lp = 0;
  for (let i = 0; i < n; i++) {
    lp = lp * 0.97 + (Math.random() * 2 - 1) * 0.03;
    d[i] = lp * 6;
  }
  const s = ac.createBufferSource(),
    f = ac.createBiquadFilter(),
    g = ac.createGain();
  s.buffer = buf;
  f.type = "bandpass";
  f.Q.value = 1.2;
  f.frequency.setValueAtTime(300, t);
  f.frequency.linearRampToValueAtTime(700, t + dur * 0.5);
  f.frequency.linearRampToValueAtTime(350, t + dur);
  g.gain.setValueAtTime(0.0001, t);
  g.gain.exponentialRampToValueAtTime(vol, t + dur * 0.35);
  g.gain.exponentialRampToValueAtTime(0.0001, t + dur);
  s.connect(f);
  f.connect(g);
  out(ac, b, g, 0.5);
  s.start(t);
}

/** Short organ chord: swells, holds and sinks into the echo. */
function organ(ac: AudioContext, b: Bus, t: number, notes: number[], dur: number, vol: number) {
  const lp = ac.createBiquadFilter(),
    g = ac.createGain();
  lp.type = "lowpass";
  lp.frequency.setValueAtTime(500, t);
  lp.frequency.linearRampToValueAtTime(1600, t + 1);
  lp.Q.value = 0.6;
  g.gain.setValueAtTime(0.0001, t);
  g.gain.exponentialRampToValueAtTime(vol, t + 0.7);
  g.gain.setValueAtTime(vol, t + dur * 0.45);
  g.gain.exponentialRampToValueAtTime(0.0001, t + dur);
  lp.connect(g);
  out(ac, b, g, 0.6);
  for (const f of notes) {
    for (const [type, mul, amp] of [
      ["sawtooth", 1, 0.35],
      ["square", 2, 0.12],
      ["sine", 0.5, 0.3],
    ] as const) {
      const o = ac.createOscillator(),
        e = ac.createGain();
      o.type = type;
      o.frequency.value = f * mul;
      o.detune.value = (Math.random() - 0.5) * 6;
      e.gain.value = amp;
      o.connect(e);
      e.connect(lp);
      o.start(t);
      o.stop(t + dur + 0.1);
    }
  }
}

function cathedral(ac: AudioContext, id: string, v: number) {
  const b = bus(ac, v);
  const t = ac.currentTime + 0.05;
  if (id === "cathedralBells") {
    // Three descending bells (E, C, G), a cold echo and a quiet drone.
    drone(ac, b, t, 55, 6.5, 0.05);
    wind(ac, b, t, 6, 0.05);
    bell(ac, b, t, 329.6, 0.32, 6);
    bell(ac, b, t + 0.6, 261.6, 0.3, 6.5);
    bell(ac, b, t + 1.2, 196, 0.32, 7);
  } else if (id === "clockTower") {
    // Escapement ticks (four clicks), then a deep hour strike three times.
    wind(ac, b, t, 9, 0.06);
    for (let i = 0; i < 4; i++) {
      const tt = t + i * 0.55;
      noise(ac, b, tt, 0.012, i % 2 ? 2600 : 3400, 0.6, 9);
      noise(ac, b, tt + 0.006, 0.08, 1800, 0.08, 30);
    }
    drone(ac, b, t + 2.2, 41.2, 7, 0.05);
    for (let k = 0; k < 3; k++) bell(ac, b, t + 2.3 + k * 2, 110, 0.38, 7, 1800);
  } else {
    organ(ac, b, t, [87.3, 130.8, 174.6, 220, 261.6, 349.2], 4.2, 0.05);
  }
}

// ── Heraldic: crystal, celesta, pocket watch ────────────────────────────────────────────────────────────
// Thinner and shorter than Cathedral: a small room instead of a stone hall (1.8 s echo, high-cut), moderate volume,
// through a compressor.

type Room = { ac: AudioContext; bus: GainNode; t: number };
let roomIr: { ac: AudioContext; buf: AudioBuffer } | null = null;

/** Small-room response: noise decaying over 1.8 s. */
function smallRoom(ac: AudioContext): AudioBuffer {
  if (roomIr?.ac === ac) return roomIr.buf;
  const len = Math.floor(ac.sampleRate * 1.8),
    buf = ac.createBuffer(2, len, ac.sampleRate);
  for (let c = 0; c < 2; c++) {
    const d = buf.getChannelData(c);
    for (let i = 0; i < len; i++) d[i] = (Math.random() * 2 - 1) * Math.pow(1 - i / len, 3.2);
  }
  roomIr = { ac, buf };
  return buf;
}

function room(ac: AudioContext, v: number): Room {
  const master = ac.createGain();
  master.gain.value = 0.55 * v;
  master.connect(ac.destination);
  const bus = ac.createGain();
  const comp = ac.createDynamicsCompressor();
  comp.threshold.value = -18;
  comp.ratio.value = 3;
  bus.connect(comp);
  comp.connect(master);
  const top = ac.createBiquadFilter();
  top.type = "lowpass";
  top.frequency.value = 4200;
  const conv = ac.createConvolver();
  conv.buffer = smallRoom(ac);
  const wet = ac.createGain();
  wet.gain.value = 0.32;
  bus.connect(top);
  top.connect(conv);
  conv.connect(wet);
  wet.connect(master);
  return { ac, bus, t: ac.currentTime + 0.03 };
}

/** A single tone with a strike-decay envelope; `lp` cuts the highs. */
function tone(
  r: Room,
  type: OscillatorType,
  f: number,
  t: number,
  dur: number,
  peak: number,
  att = 0.005,
  lp?: number,
) {
  const o = r.ac.createOscillator(),
    g = r.ac.createGain();
  o.type = type;
  o.frequency.value = f;
  g.gain.setValueAtTime(0.0001, t);
  g.gain.exponentialRampToValueAtTime(peak, t + att);
  g.gain.exponentialRampToValueAtTime(0.0001, t + dur);
  o.connect(g);
  if (lp) {
    const fl = r.ac.createBiquadFilter();
    fl.type = "lowpass";
    fl.frequency.value = lp;
    g.connect(fl);
    fl.connect(r.bus);
  } else g.connect(r.bus);
  o.start(t);
  o.stop(t + dur + 0.05);
}

/** Crystal bell: inharmonic overtones 2.76 / 5.4 / 8.93. */
function crystal(r: Room, f: number, t: number, dur: number, g: number) {
  for (const [m, a, d] of [
    [1, 1, 1],
    [2.76, 0.42, 0.6],
    [5.4, 0.2, 0.35],
    [8.93, 0.07, 0.2],
  ])
    tone(r, "sine", f * m, t, dur * d, g * a, 0.004);
}
/** Warm "felt" piano underneath: a filtered triangle plus a quiet octave overtone. */
function felt(r: Room, f: number, t: number, dur: number, g: number) {
  tone(r, "triangle", f, t, dur, g, 0.008, 1300);
  tone(r, "sine", f * 2, t, dur * 0.5, g * 0.25, 0.008, 1600);
}
/** Celesta: a pure tone; the second and fourth harmonics are shorter. */
function celestaNote(r: Room, f: number, t: number, dur: number, g: number) {
  tone(r, "sine", f, t, dur, g, 0.005);
  tone(r, "sine", f * 4, t, dur * 0.3, g * 0.22, 0.003);
  tone(r, "sine", f * 2, t, dur * 0.6, g * 0.3, 0.004);
}

function heraldic(ac: AudioContext, id: string, v: number) {
  const r = room(ac, v);
  const t = r.t;
  if (id === "crystalChime") {
    // Notification: crystal chime E6 (+ B6) over a warm piano E5, ≈ 1.6 s.
    crystal(r, 1318.5, t, 1.6, 0.14);
    crystal(r, 1975.5, t + 0.05, 1.1, 0.05);
    felt(r, 659.25, t, 1.3, 0.13);
    felt(r, 987.77, t + 0.01, 1.0, 0.05);
  } else if (id === "celesta") {
    // Agent finished: a short major arpeggio C–E–G–C, ≈ 1.2 s.
    [523.25, 659.25, 783.99, 1046.5].forEach((f, i) => celestaNote(r, f, t + i * 0.075, i === 3 ? 1.4 : 0.8, 0.11));
  } else {
    // Reminder: two pocket-watch notes G6 → E6, ≈ 1.3 s.
    crystal(r, 1567.98, t, 0.9, 0.12);
    crystal(r, 1318.51, t + 0.26, 1.2, 0.12);
    felt(r, 783.99, t + 0.26, 0.9, 0.05);
  }
}

// ── Grimoire: singing bowl, quill and bell, page and choir, seal, gong ──────────────────────────────────
// Everything goes through a generated ≈ 5 s stone-library response and a compressor; moderate volume (0.55 × slider).

type Lib = { ac: AudioContext; master: GainNode; rev: ConvolverNode; t: number };
let libIr: { ac: AudioContext; buf: AudioBuffer } | null = null;

/** Stone-library response: dark (smoothed) noise decaying over 5.2 s. */
function library(ac: AudioContext): AudioBuffer {
  if (libIr?.ac === ac) return libIr.buf;
  const len = Math.floor(ac.sampleRate * 5.2),
    buf = ac.createBuffer(2, len, ac.sampleRate);
  for (let c = 0; c < 2; c++) {
    const d = buf.getChannelData(c);
    let lp = 0;
    for (let i = 0; i < len; i++) {
      lp = lp * 0.82 + (Math.random() * 2 - 1) * 0.18;
      d[i] = lp * Math.pow(1 - i / len, 3.2) * 2.2;
    }
  }
  libIr = { ac, buf };
  return buf;
}

function lib(ac: AudioContext, v: number): Lib {
  const master = ac.createGain();
  master.gain.value = 0.55 * v;
  const comp = ac.createDynamicsCompressor();
  comp.threshold.value = -18;
  comp.ratio.value = 3;
  master.connect(comp);
  comp.connect(ac.destination);
  const rev = ac.createConvolver();
  rev.buffer = library(ac);
  const rg = ac.createGain();
  rg.gain.value = 0.9;
  rev.connect(rg);
  rg.connect(master);
  return { ac, master, rev, t: ac.currentTime + 0.05 };
}

/** Dry and wet (echo) signals of a node. */
function send(l: Lib, node: AudioNode, wet: number) {
  const d = l.ac.createGain();
  d.gain.value = 1 - wet * 0.5;
  node.connect(d);
  d.connect(l.master);
  const w = l.ac.createGain();
  w.gain.value = wet;
  node.connect(w);
  w.connect(l.rev);
}

function env(l: Lib, t: number, a: number, peak: number, dur: number): GainNode {
  const g = l.ac.createGain();
  g.gain.setValueAtTime(0.0001, t);
  g.gain.exponentialRampToValueAtTime(peak, t + a);
  g.gain.exponentialRampToValueAtTime(0.0001, t + dur);
  return g;
}

function osc(
  l: Lib,
  t: number,
  type: OscillatorType,
  f: number,
  dur: number,
  to: AudioNode,
  detune = 0,
): OscillatorNode {
  const o = l.ac.createOscillator();
  o.type = type;
  o.frequency.value = f;
  if (detune) o.detune.value = detune;
  o.connect(to);
  o.start(t);
  o.stop(t + dur + 0.1);
  return o;
}

/** A set of partials [ratio, gain, duration fraction], each as a pair of slightly detuned sines (beating). */
function partials(
  l: Lib,
  t: number,
  f0: number,
  list: number[][],
  dur: number,
  vol: number,
  wet: number,
  bend?: number,
) {
  for (const [r, a, dk] of list)
    for (const b of [-0.6, 0.6]) {
      const g = env(l, t, 0.012, vol * a, dur * dk);
      const o = osc(l, t, "sine", f0 * r + b * (r > 1 ? 0.8 : 0.4), dur * dk, g);
      if (bend) o.frequency.exponentialRampToValueAtTime(f0 * r * bend, t + dur * dk);
      send(l, g, wet);
    }
}

/** Noise through a filter sweeping f1 → f2 (quill, rustle, crackle). Returns the gain node for the envelope. */
function hiss(
  l: Lib,
  t: number,
  dur: number,
  f1: number,
  f2: number,
  q: number,
  wet: number,
  type: BiquadFilterType = "bandpass",
): GainNode {
  const ac = l.ac,
    n = Math.floor(ac.sampleRate * dur) + 1,
    b = ac.createBuffer(1, n, ac.sampleRate),
    d = b.getChannelData(0);
  for (let i = 0; i < n; i++) d[i] = Math.random() * 2 - 1;
  const s = ac.createBufferSource(),
    fl = ac.createBiquadFilter(),
    g = ac.createGain();
  s.buffer = b;
  fl.type = type;
  fl.Q.value = q;
  fl.frequency.setValueAtTime(f1, t);
  fl.frequency.exponentialRampToValueAtTime(f2, t + dur);
  g.gain.value = 0.0001;
  s.connect(fl);
  fl.connect(g);
  send(l, g, wet);
  s.start(t);
  return g;
}

function grimoire(ac: AudioContext, id: string, v: number) {
  const l = lib(ac, v);
  const t = l.t;
  if (id === "singingBowl") {
    // Notification: singing bowl A2 (partials 1 / 2.71 / 5.15 / 8.1 with beating) and a glass-harmonica chord above it.
    partials(
      l,
      t,
      110,
      [
        [1, 0.5, 1],
        [2.71, 0.28, 0.8],
        [5.15, 0.12, 0.55],
        [8.1, 0.05, 0.35],
      ],
      7,
      0.16,
      0.8,
    );
    [146.8, 220, 277.2, 349.2].forEach((f, i) => {
      const tt = t + 0.25 + i * 0.12,
        g = env(l, tt, 0.35, 0.045, 4.6);
      osc(l, tt, "sine", f, 4.6, g);
      osc(l, tt, "triangle", f * 2, 4.6, g, 4);
      send(l, g, 0.9);
    });
  } else if (id === "quillChime") {
    // Reminder: three quill strokes on parchment, then a soft low bell G3.
    [0, 0.2, 0.36].forEach((d, i) => {
      const g = hiss(l, t + d, 0.16 + i * 0.03, 5200 - i * 600, 2600, 2.2, 0.25);
      g.gain.setValueAtTime(0.0001, t + d);
      g.gain.linearRampToValueAtTime(0.22, t + d + 0.02);
      g.gain.linearRampToValueAtTime(0.0001, t + d + 0.18 + i * 0.03);
    });
    partials(
      l,
      t + 0.75,
      196,
      [
        [1, 0.5, 1],
        [2.4, 0.22, 0.6],
        [3.9, 0.1, 0.4],
        [5.4, 0.05, 0.25],
      ],
      3.6,
      0.14,
      0.7,
    );
  } else if (id === "pageChoir") {
    // Agent finished: a page rustle, then a quiet choral "ah" (formant filters at 720 and 1150 Hz) that swells and fades.
    const g = hiss(l, t, 0.6, 700, 3400, 0.9, 0.35);
    g.gain.setValueAtTime(0.0001, t);
    g.gain.linearRampToValueAtTime(0.16, t + 0.18);
    g.gain.linearRampToValueAtTime(0.05, t + 0.3);
    g.gain.linearRampToValueAtTime(0.12, t + 0.38);
    g.gain.exponentialRampToValueAtTime(0.0001, t + 0.6);
    const t2 = t + 0.55,
      lp = ac.createBiquadFilter(),
      f1 = ac.createBiquadFilter(),
      f2 = ac.createBiquadFilter(),
      pad = ac.createGain();
    lp.type = "lowpass";
    lp.frequency.value = 2200;
    f1.type = "bandpass";
    f1.frequency.value = 720;
    f1.Q.value = 5;
    f2.type = "bandpass";
    f2.frequency.value = 1150;
    f2.Q.value = 6;
    pad.gain.setValueAtTime(0.0001, t2);
    pad.gain.exponentialRampToValueAtTime(0.32, t2 + 1.5);
    pad.gain.exponentialRampToValueAtTime(0.0001, t2 + 4.8);
    lp.connect(f1);
    lp.connect(f2);
    f1.connect(pad);
    f2.connect(pad);
    send(l, pad, 0.85);
    // Voices D3–A3–D4–F♯4, each three detuned saws with gentle vibrato.
    [146.8, 220, 293.7, 370].forEach((f, i) =>
      [-7, 0, 7].forEach((dt, j) => {
        const vg = ac.createGain(),
          lfo = ac.createOscillator(),
          lg = ac.createGain();
        vg.gain.value = 0.05;
        vg.connect(lp);
        const o = osc(l, t2, "sawtooth", f, 4.9, vg, dt);
        lfo.frequency.value = 4.6 + ((i * 3 + j) % 5) * 0.2;
        lg.gain.value = 3;
        lfo.connect(lg);
        lg.connect(o.detune);
        lfo.start(t2);
        lfo.stop(t2 + 5);
      }),
    );
  } else if (id === "waxSeal") {
    // Seal stamp: a dull thud (tone falling 120 → 42 Hz), a click and a short wooden echo.
    const g = env(l, t, 0.004, 0.55, 0.45);
    osc(l, t, "sine", 120, 0.45, g).frequency.exponentialRampToValueAtTime(42, t + 0.18);
    send(l, g, 0.3);
    const k = hiss(l, t, 0.05, 1800, 500, 1.2, 0.2, "lowpass");
    k.gain.setValueAtTime(0.35, t);
    k.gain.exponentialRampToValueAtTime(0.0001, t + 0.05);
    const w = env(l, t + 0.01, 0.003, 0.12, 0.14);
    osc(l, t + 0.01, "triangle", 410, 0.14, w);
    send(l, w, 0.3);
  } else {
    // Cracked low gong: E2 partials with a slight pitch drop, a dry crackle and an overdriven overtone.
    partials(
      l,
      t,
      82,
      [
        [1, 0.5, 1],
        [1.48, 0.3, 0.7],
        [2.03, 0.25, 0.6],
        [2.71, 0.16, 0.45],
        [3.6, 0.1, 0.3],
        [4.93, 0.06, 0.2],
      ],
      4.4,
      0.16,
      0.6,
      0.97,
    );
    const ws = ac.createWaveShaper(),
      curve = new Float32Array(256);
    for (let i = 0; i < 256; i++) curve[i] = Math.tanh((i / 128 - 1) * 6);
    ws.curve = curve;
    const cg = env(l, t, 0.005, 0.05, 1.1);
    osc(l, t, "sine", 82 * 2.03 + 3, 1.1, ws);
    ws.connect(cg);
    send(l, cg, 0.5);
    const cr = hiss(l, t, 0.09, 3000, 900, 0.8, 0.4, "highpass");
    cr.gain.setValueAtTime(0.18, t);
    cr.gain.exponentialRampToValueAtTime(0.0001, t + 0.09);
  }
}

// ── Demon Hunter: a drawn blade, a far bell, a night chant, the thunder of victory ──────────────────────
// Through the same stone room as Grimoire.

/** A great drum: the skin falls from 95 to 38 Hz, with the thud of the stick. */
function drum(l: Lib, t: number, peak: number) {
  const g = env(l, t, 0.006, peak, 1.6);
  osc(l, t, "sine", 95, 1.6, g).frequency.exponentialRampToValueAtTime(38, t + 0.35);
  send(l, g, 0.55);
  const k = hiss(l, t, 0.16, 420, 90, 0.8, 0.5, "lowpass");
  k.gain.setValueAtTime(peak * 0.9, t);
  k.gain.exponentialRampToValueAtTime(0.0001, t + 0.16);
}

/** A choir: detuned saws through two vowel formants, opening from "oo" to "ah" as it swells. */
function choir(l: Lib, t: number, notes: number[], rise: number, dur: number, peak: number) {
  const ac = l.ac;
  const pad = env(l, t, rise, peak, dur);
  send(l, pad, 0.9);
  const open = [
    [330, 700, 4, 1],
    [800, 1120, 6, 0.6],
    [2400, 2700, 8, 0.14],
  ].map(([from, to, q, gain]) => {
    const f = ac.createBiquadFilter();
    const g = ac.createGain();
    f.type = "bandpass";
    f.Q.value = q;
    f.frequency.setValueAtTime(from, t);
    f.frequency.exponentialRampToValueAtTime(to, t + rise);
    g.gain.value = gain;
    f.connect(g);
    g.connect(pad);
    return f;
  });
  for (const f of notes)
    for (const cents of [-9, 7]) {
      const voice = ac.createGain();
      voice.gain.value = 0.32 / Math.sqrt(notes.length);
      for (const x of open) voice.connect(x);
      osc(l, t, "sawtooth", f, dur, voice, cents);
    }
}

const HUNTER_LEVEL: Record<string, number> = { bladeDraw: 3.2, huntBell: 2.1, nightChant: 2.2, huntTriumph: 1.7 };

function hunter(ac: AudioContext, id: string, v: number) {
  // Measured against the other styles: a blade is mostly air and would be lost at the common level.
  const l = lib(ac, v * (HUNTER_LEVEL[id] ?? 1));
  const t = l.t;
  if (id === "bladeDraw") {
    // Notification: steel slides out of the scabbard (noise sweeping up), then the blade rings.
    const g = hiss(l, t, 0.42, 1500, 7200, 3.2, 0.3);
    g.gain.setValueAtTime(0.0001, t);
    g.gain.exponentialRampToValueAtTime(0.2, t + 0.3);
    g.gain.exponentialRampToValueAtTime(0.0001, t + 0.42);
    const ring = [
      [1, 0.4, 1],
      [2.76, 0.3, 0.7],
      [5.4, 0.16, 0.45],
      [8.93, 0.08, 0.3],
    ];
    partials(l, t + 0.36, 620, ring, 2.4, 0.08, 0.6);
  } else if (id === "huntBell") {
    // Reminder: a low bell far away, struck twice.
    const bell = [
      [0.5, 0.35, 1],
      [1, 0.5, 0.9],
      [1.2, 0.3, 0.7],
      [2, 0.22, 0.5],
      [2.98, 0.1, 0.3],
    ];
    partials(l, t, 147, bell, 4.2, 0.15, 0.85);
    partials(l, t + 1.1, 147, bell, 4.2, 0.1, 0.9);
  } else if (id === "nightChant") {
    // Agent: low voices swell on an open fifth, D2–A2–D3, over one distant drum.
    drum(l, t, 0.3);
    choir(l, t, [73.4, 110, 146.8], 1.1, 4, 0.5);
  } else {
    // A finished task: two drum strokes; the choir swells from D minor and opens into D major; a high bell at the peak.
    drum(l, t, 0.75);
    drum(l, t + 0.32, 0.5);
    choir(l, t + 0.1, [73.4, 110, 146.8, 174.6], 0.7, 2.2, 0.45);
    choir(l, t + 1.1, [73.4, 146.8, 220, 293.7, 370], 0.9, 4, 0.6);
    const bell = [
      [1, 0.4, 1],
      [2, 0.25, 0.7],
      [3.01, 0.12, 0.4],
    ];
    partials(l, t + 1.9, 587.3, bell, 3.4, 0.09, 0.9);
  }
}

// ── Ice Citadel: ice bells, aurora pad, crackle and horn, ice pick, groaning ice ────────────────────────
// The echo is a generated ≈ 7.5 s response of a huge cold cave (early wall reflections and a darker tail) with a 45 ms
// pre-delay; moderate volume (0.6 × slider) through a compressor.

type Cave = { ac: AudioContext; dry: GainNode; revIn: AudioNode; t: number };
let caveIr: { ac: AudioContext; buf: AudioBuffer } | null = null;

/** Ice-cave response: noise that darkens and decays over `sec` seconds, with dense early reflections. */
function cavern(ac: AudioContext, sec = 7.5): AudioBuffer {
  if (caveIr?.ac === ac) return caveIr.buf;
  const sr = ac.sampleRate,
    len = Math.floor(sr * sec),
    b = ac.createBuffer(2, len, sr);
  for (let c = 0; c < 2; c++) {
    const d = b.getChannelData(c),
      step = Math.floor(sr * (0.031 + c * 0.007));
    let lp = 0;
    for (let i = 0; i < len; i++) {
      const x = i / len,
        k = 0.15 + 0.7 * x;
      lp = lp * k + (Math.random() * 2 - 1) * (1 - k);
      const early = i % step < 30 && x < 0.08 ? 0.6 : 0;
      d[i] = (lp * 1.9 + early * (Math.random() - 0.5)) * Math.pow(1 - x, 2.1);
    }
  }
  caveIr = { ac, buf: b };
  return b;
}

function cave(ac: AudioContext, v: number): Cave {
  const master = ac.createGain();
  master.gain.value = 0.6 * v;
  const comp = ac.createDynamicsCompressor();
  comp.threshold.value = -18;
  comp.ratio.value = 3.5;
  comp.attack.value = 0.01;
  master.connect(comp);
  comp.connect(ac.destination);
  const rev = ac.createConvolver();
  rev.buffer = cavern(ac);
  const pre = ac.createDelay(1);
  pre.delayTime.value = 0.045;
  const wet = ac.createGain();
  wet.gain.value = 0.7;
  pre.connect(rev);
  rev.connect(wet);
  wet.connect(master);
  const dry = ac.createGain();
  dry.gain.value = 0.55;
  dry.connect(master);
  return { ac, dry, revIn: pre, t: ac.currentTime + 0.05 };
}

/** Route a node as a dry signal (`dryAmt` share, optionally panned) and into the cave echo. */
function icy(c: Cave, node: AudioNode, dryAmt = 1, pan?: number) {
  let n = node;
  if (pan != null && c.ac.createStereoPanner) {
    const p = c.ac.createStereoPanner();
    p.pan.value = pan;
    node.connect(p);
    n = p;
  }
  const g = c.ac.createGain();
  g.gain.value = dryAmt;
  n.connect(g);
  g.connect(c.dry);
  n.connect(c.revIn);
}

/** Glassy ice bell: inharmonic overtones (1 / 2.76 / 5.4 / 8.93 / 13.34) in slightly detuned pairs. */
function glass(c: Cave, t: number, f: number, vol: number, len: number, pan?: number) {
  const ac = c.ac,
    g = ac.createGain();
  g.gain.value = vol;
  icy(c, g, 0.5, pan);
  [
    [1, 1, 1],
    [2.76, 0.5, 0.6],
    [5.4, 0.3, 0.4],
    [8.93, 0.16, 0.28],
    [13.34, 0.08, 0.2],
  ].forEach(([r, a, dk], i) =>
    [-1, 1].forEach((s) => {
      const o = ac.createOscillator(),
        e = ac.createGain(),
        dur = len * dk;
      o.type = "sine";
      o.frequency.value = f * r * (1 + s * 0.0012 * (i + 1));
      e.gain.setValueAtTime(0.0001, t);
      e.gain.exponentialRampToValueAtTime(a * 0.45, t + 0.004);
      e.gain.exponentialRampToValueAtTime(0.0001, t + dur);
      o.connect(e);
      e.connect(g);
      o.start(t);
      o.stop(t + dur + 0.05);
    }),
  );
}

/** A filtered noise burst (crackle, knock, ice noise); returns the filter so it can be automated. */
function shard(
  c: Cave,
  t: number,
  dur: number,
  type: BiquadFilterType,
  freq: number,
  q: number,
  vol: number,
  shape = 2,
  dryAmt = 1,
): BiquadFilterNode {
  const ac = c.ac,
    n = Math.max(1, Math.floor(ac.sampleRate * dur)),
    b = ac.createBuffer(1, n, ac.sampleRate),
    d = b.getChannelData(0);
  for (let i = 0; i < n; i++) d[i] = (Math.random() * 2 - 1) * Math.pow(1 - i / n, shape);
  const s = ac.createBufferSource(),
    f = ac.createBiquadFilter(),
    g = ac.createGain();
  s.buffer = b;
  f.type = type;
  f.frequency.value = freq;
  f.Q.value = q;
  g.gain.value = vol;
  s.connect(f);
  f.connect(g);
  icy(c, g, dryAmt);
  s.start(t);
  return f;
}

function citadel(ac: AudioContext, id: string, v: number) {
  const c = cave(ac, v);
  const t = c.t;
  if (id === "iceBells") {
    // Notification: five ice bells C7–E7–G7–B7–E7 panned left to right, with a thin ice ring at the start.
    [
      [2093, 0],
      [2637, 0.11],
      [3136, 0.22],
      [3951, 0.36],
      [2637, 0.62],
    ].forEach(([f, d], i) => glass(c, t + d, f, 0.16 - i * 0.015, 2.6 - i * 0.2, i % 2 ? 0.45 : -0.45));
    shard(c, t, 0.02, "highpass", 6000, 0.7, 0.12, 3);
  } else if (id === "iceHorn") {
    // Reminder: ice quietly cracks (thinning small clicks and a low creak), then a distant low horn D2.
    for (let i = 0; i < 9; i++)
      shard(
        c,
        t + Math.pow(i / 9, 1.6) * 0.9 + Math.random() * 0.03,
        0.012 + Math.random() * 0.01,
        "bandpass",
        3000 + Math.random() * 3500,
        6,
        0.32,
        3,
        0.9,
      );
    const cr = shard(c, t + 0.15, 0.9, "bandpass", 420, 5, 0.18, 1, 0.6);
    cr.frequency.setValueAtTime(380, t + 0.15);
    cr.frequency.linearRampToValueAtTime(240, t + 1.05);
    const h = t + 1.25,
      lp = ac.createBiquadFilter(),
      g = ac.createGain();
    lp.type = "lowpass";
    lp.frequency.setValueAtTime(220, h);
    lp.frequency.linearRampToValueAtTime(650, h + 1.1);
    lp.frequency.linearRampToValueAtTime(300, h + 3.2);
    g.gain.setValueAtTime(0.0001, h);
    g.gain.exponentialRampToValueAtTime(0.11, h + 0.9);
    g.gain.setValueAtTime(0.11, h + 1.9);
    g.gain.exponentialRampToValueAtTime(0.0001, h + 3.6);
    lp.connect(g);
    icy(c, g, 0.25);
    (
      [
        [73.4, "sawtooth", 0.5],
        [110, "sawtooth", 0.28],
        [73.4 * 1.004, "sawtooth", 0.4],
        [36.7, "sine", 0.6],
      ] as [number, OscillatorType, number][]
    ).forEach(([f, type, a]) => {
      const o = ac.createOscillator(),
        e = ac.createGain();
      o.type = type;
      o.frequency.setValueAtTime(f * 1.02, h);
      o.frequency.exponentialRampToValueAtTime(f, h + 0.6);
      e.gain.value = a;
      o.connect(e);
      e.connect(lp);
      o.start(h);
      o.stop(h + 3.8);
    });
  } else if (id === "auroraPad") {
    // Agent finished: a shimmering aurora pad: detuned sines D3–A3–E4–F♯4–C♯5–E5 slowly swell (the filter
    // opens) and fade; the upper voices shimmer; three quiet ice bells on top.
    const g = ac.createGain(),
      lp = ac.createBiquadFilter();
    lp.type = "lowpass";
    lp.frequency.setValueAtTime(900, t);
    lp.frequency.linearRampToValueAtTime(3200, t + 2.2);
    lp.frequency.linearRampToValueAtTime(1400, t + 6);
    g.gain.setValueAtTime(0.0001, t);
    g.gain.exponentialRampToValueAtTime(0.075, t + 1.8);
    g.gain.setValueAtTime(0.075, t + 3);
    g.gain.exponentialRampToValueAtTime(0.0001, t + 6.5);
    lp.connect(g);
    icy(c, g, 0.5);
    const lfo = ac.createOscillator(),
      lg = ac.createGain();
    lfo.frequency.value = 0.35;
    lg.gain.value = 0.25;
    lfo.connect(lg);
    [146.8, 220, 329.6, 370, 554.4, 659.3].forEach((f, i) =>
      [-7, 0, 7].forEach((dt) => {
        const o = ac.createOscillator(),
          e = ac.createGain();
        o.type = "sine";
        o.frequency.value = f;
        o.detune.value = dt + (Math.random() - 0.5) * 3;
        e.gain.value = i > 3 ? 0.16 : 0.28;
        if (i > 3) lg.connect(e.gain);
        o.connect(e);
        e.connect(lp);
        o.start(t);
        o.stop(t + 6.6);
      }),
    );
    lfo.start(t);
    lfo.stop(t + 6.6);
    [1760, 2217, 2637].forEach((f, i) => glass(c, t + 1.2 + i * 0.5, f, 0.05, 3, i - 1));
  } else if (id === "icePick") {
    // Ice pick on ice: a dry click and a short ringing hit that drops slightly in pitch, almost no echo.
    shard(c, t, 0.006, "highpass", 4500, 0.8, 0.6, 4, 1.2);
    const o = ac.createOscillator(),
      e = ac.createGain();
    o.type = "sine";
    o.frequency.setValueAtTime(3400, t);
    o.frequency.exponentialRampToValueAtTime(2900, t + 0.06);
    e.gain.setValueAtTime(0.0001, t);
    e.gain.exponentialRampToValueAtTime(0.14, t + 0.002);
    e.gain.exponentialRampToValueAtTime(0.0001, t + 0.09);
    o.connect(e);
    icy(c, e, 1);
    o.start(t);
    o.stop(t + 0.12);
  } else {
    // Groaning shelf ice: a hit, a falling low noise, and a trembling drone that drops in pitch.
    shard(c, t, 0.05, "bandpass", 1800, 2, 0.35, 2, 0.8);
    const n = shard(c, t, 2.4, "lowpass", 300, 4, 0.5, 0.7, 0.6);
    n.frequency.setValueAtTime(320, t);
    n.frequency.exponentialRampToValueAtTime(90, t + 2.3);
    const lp = ac.createBiquadFilter(),
      g = ac.createGain(),
      am = ac.createGain(),
      lfo = ac.createOscillator(),
      lg = ac.createGain();
    lp.type = "lowpass";
    lp.frequency.value = 260;
    lp.Q.value = 3;
    g.gain.setValueAtTime(0.0001, t);
    g.gain.exponentialRampToValueAtTime(0.2, t + 0.25);
    g.gain.exponentialRampToValueAtTime(0.0001, t + 2.4);
    lfo.frequency.setValueAtTime(9, t);
    lfo.frequency.linearRampToValueAtTime(4, t + 2.3);
    lg.gain.value = 0.5;
    am.gain.value = 0.6;
    lfo.connect(lg);
    lg.connect(am.gain);
    lp.connect(am);
    am.connect(g);
    icy(c, g, 0.7);
    (
      [
        [58, "sawtooth"],
        [58.6, "sawtooth"],
        [29, "triangle"],
      ] as [number, OscillatorType][]
    ).forEach(([f, type]) => {
      const o = ac.createOscillator();
      o.type = type;
      o.frequency.setValueAtTime(f, t);
      o.frequency.exponentialRampToValueAtTime(f * 0.66, t + 2.2);
      o.connect(lp);
      o.start(t);
      o.stop(t + 2.5);
    });
    lfo.start(t);
    lfo.stop(t + 2.5);
  }
}

// ── Winter Forest: wind, snow, small bell, low chime ────────────────────────────────────────────────────
// An open forest, not a hall: a short dark echo (≈ 2.8 s) with faint reflections off trunks. The mood slightly changes
// the sound: Dusk is lower and quieter, Frost higher and clearer, Fog in between. Volume as in other themes
// (compressor, 0.55 × volume).

/** How the mood changes the sound: multipliers for pitch, gain and brightness (cutoff frequency). */
export type WinterTone = { pitch: number; gain: number; bright: number };
export function winterTone(mood: string | undefined): WinterTone {
  if (mood === "dusk") return { pitch: 0.84, gain: 0.82, bright: 0.7 };
  if (mood === "frost") return { pitch: 1.12, gain: 1, bright: 1.35 };
  return { pitch: 1, gain: 1, bright: 1 };
}

type Wood = { ac: AudioContext; dry: GainNode; rev: AudioNode; t: number };
let woodIr: { ac: AudioContext; buf: AudioBuffer } | null = null;

/** Winter-forest response: noise that quickly darkens and decays, with sparse reflections off trunks. */
function woods(ac: AudioContext): AudioBuffer {
  if (woodIr?.ac === ac) return woodIr.buf;
  const sr = ac.sampleRate,
    len = Math.floor(sr * 2.8),
    b = ac.createBuffer(2, len, sr);
  for (let c = 0; c < 2; c++) {
    const d = b.getChannelData(c);
    let lp = 0;
    for (let i = 0; i < len; i++) {
      const x = i / len,
        k = 0.5 + 0.45 * x;
      lp = lp * k + (Math.random() * 2 - 1) * (1 - k);
      const tap = i % Math.floor(sr * (0.067 + c * 0.013)) < 24 && x < 0.25 ? 0.35 * (Math.random() - 0.5) : 0;
      d[i] = (lp * 1.6 + tap) * Math.pow(1 - x, 2.6);
    }
  }
  woodIr = { ac, buf: b };
  return b;
}

function wood(ac: AudioContext, v: number): Wood {
  const master = ac.createGain();
  master.gain.value = 0.55 * v;
  const comp = ac.createDynamicsCompressor();
  comp.threshold.value = -20;
  comp.ratio.value = 3;
  master.connect(comp);
  comp.connect(ac.destination);
  const rev = ac.createConvolver();
  rev.buffer = woods(ac);
  const wet = ac.createGain();
  wet.gain.value = 0.45;
  rev.connect(wet);
  wet.connect(master);
  const dry = ac.createGain();
  dry.gain.value = 0.7;
  dry.connect(master);
  return { ac, dry, rev, t: ac.currentTime + 0.04 };
}

function into(w: Wood, node: AudioNode, dryAmt = 1, pan?: number) {
  let n = node;
  if (pan != null && w.ac.createStereoPanner) {
    const p = w.ac.createStereoPanner();
    p.pan.value = pan;
    node.connect(p);
    n = p;
  }
  const g = w.ac.createGain();
  g.gain.value = dryAmt;
  n.connect(g);
  g.connect(w.dry);
  n.connect(w.rev);
}

/** Filtered noise: wind (long, "breathing" filter) or crunch (short bursts). Returns the filter and gain. */
function hush(
  w: Wood,
  t: number,
  dur: number,
  type: BiquadFilterType,
  freq: number,
  q: number,
  smooth: number,
): { f: BiquadFilterNode; g: GainNode } {
  const ac = w.ac,
    n = Math.max(1, Math.floor(ac.sampleRate * dur)),
    b = ac.createBuffer(1, n, ac.sampleRate),
    d = b.getChannelData(0);
  let lp = 0;
  for (let i = 0; i < n; i++) {
    lp = lp * smooth + (Math.random() * 2 - 1) * (1 - smooth);
    d[i] = smooth ? lp * (1 / Math.sqrt(1 - smooth)) : Math.random() * 2 - 1;
  }
  const s = ac.createBufferSource(),
    f = ac.createBiquadFilter(),
    g = ac.createGain();
  s.buffer = b;
  f.type = type;
  f.frequency.value = freq;
  f.Q.value = q;
  s.connect(f);
  f.connect(g);
  s.start(t); // the buffer is exactly the duration long, so the source ends on its own
  return { f, g };
}

/** Small bell: pure overtones of a small bell (1 / 2.4 / 4.1 / 6.2), soft attack, long decay. */
function tinkle(w: Wood, t: number, f: number, vol: number, len: number, pan?: number) {
  const ac = w.ac,
    g = ac.createGain();
  g.gain.value = vol;
  into(w, g, 0.6, pan);
  [
    [1, 1, 1],
    [2.4, 0.35, 0.55],
    [4.1, 0.16, 0.35],
    [6.2, 0.07, 0.2],
  ].forEach(([r, a, dk]) => {
    const o = ac.createOscillator(),
      e = ac.createGain(),
      dur = len * dk;
    o.type = "sine";
    o.frequency.value = f * r;
    e.gain.setValueAtTime(0.0001, t);
    e.gain.exponentialRampToValueAtTime(a * 0.5, t + 0.008);
    e.gain.exponentialRampToValueAtTime(0.0001, t + dur);
    o.connect(e);
    e.connect(g);
    o.start(t);
    o.stop(t + dur + 0.05);
  });
}

function winter(ac: AudioContext, id: string, v: number, tone: WinterTone) {
  const w = wood(ac, v * tone.gain);
  const t = w.t,
    P = tone.pitch,
    B = tone.bright;
  if (id === "winterWind") {
    // Notification: a soft gust of wind between trunks: noise whose filter rises and falls, panned left to right.
    const { f, g } = hush(w, t, 2.2, "bandpass", 380 * P, 1.4, 0.92);
    f.frequency.setValueAtTime(320 * P, t);
    f.frequency.linearRampToValueAtTime(900 * P * B, t + 0.8);
    f.frequency.linearRampToValueAtTime(420 * P, t + 2.1);
    g.gain.setValueAtTime(0.0001, t);
    g.gain.exponentialRampToValueAtTime(0.32, t + 0.7);
    g.gain.exponentialRampToValueAtTime(0.0001, t + 2.2);
    const p = ac.createStereoPanner ? ac.createStereoPanner() : null;
    if (p) {
      p.pan.setValueAtTime(-0.5, t);
      p.pan.linearRampToValueAtTime(0.5, t + 2.1);
      g.connect(p);
      into(w, p, 0.8);
    } else into(w, g, 0.8);
    // Wind whistling in branches: a thin higher layer.
    const hi = hush(w, t + 0.3, 1.5, "bandpass", 1800 * P * B, 6, 0.6);
    hi.g.gain.setValueAtTime(0.0001, t + 0.3);
    hi.g.gain.exponentialRampToValueAtTime(0.04, t + 0.9);
    hi.g.gain.exponentialRampToValueAtTime(0.0001, t + 1.8);
    into(w, hi.g, 0.5, 0.2);
  } else if (id === "snowBell") {
    // Reminder: two steps in snow (crunch as small bursts) and a distant bell struck twice.
    for (const step of [0, 0.42]) {
      for (let i = 0; i < 7; i++) {
        const at = t + step + i * 0.018 + Math.random() * 0.012;
        const c = hush(w, at, 0.03, "bandpass", (2200 + Math.random() * 1600) * B, 1.2, 0);
        c.g.gain.setValueAtTime(0.18 * (1 - i / 9), at);
        c.g.gain.exponentialRampToValueAtTime(0.0001, at + 0.03);
        into(w, c.g, 1, step ? 0.25 : -0.25);
      }
      const body = hush(w, t + step, 0.16, "lowpass", 700 * B, 0.8, 0.3);
      body.g.gain.setValueAtTime(0.16, t + step);
      body.g.gain.exponentialRampToValueAtTime(0.0001, t + step + 0.16);
      into(w, body.g, 1);
    }
    tinkle(w, t + 0.95, 1568 * P, 0.11, 2.6, 0.35);
    tinkle(w, t + 1.35, 1318.5 * P, 0.08, 2.8, 0.35);
  } else {
    // Agent: a quiet low chime: two soft strikes (a fifth down) with a long warm decay and faint wind.
    const strike = (at: number, f: number, vol: number) => {
      const g = ac.createGain(),
        lp = ac.createBiquadFilter();
      lp.type = "lowpass";
      lp.frequency.value = 1400 * B;
      g.gain.value = vol;
      g.connect(lp);
      into(w, lp, 0.7);
      [
        [1, 1, 1],
        [2, 0.3, 0.6],
        [2.76, 0.18, 0.45],
        [0.5, 0.4, 1.1],
      ].forEach(([r, a, dk], i) =>
        [-1, 1].forEach((sg) => {
          const o = ac.createOscillator(),
            e = ac.createGain(),
            dur = 3.2 * dk;
          o.type = "sine";
          o.frequency.value = f * r * (1 + sg * 0.0008 * (i + 1));
          e.gain.setValueAtTime(0.0001, at);
          e.gain.exponentialRampToValueAtTime(a * 0.4, at + 0.012);
          e.gain.exponentialRampToValueAtTime(0.0001, at + dur);
          o.connect(e);
          e.connect(g);
          o.start(at);
          o.stop(at + dur + 0.05);
        }),
      );
    };
    strike(t, 392 * P, 0.22);
    strike(t + 0.55, 261.6 * P, 0.2);
    const air = hush(w, t, 3.4, "bandpass", 300 * P, 1, 0.95);
    air.g.gain.setValueAtTime(0.0001, t);
    air.g.gain.exponentialRampToValueAtTime(0.05, t + 1.2);
    air.g.gain.exponentialRampToValueAtTime(0.0001, t + 3.4);
    into(w, air.g, 0.5);
  }
}
