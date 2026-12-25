// "Theme sound" resolves by style and role; Cathedral synthesis goes through WebAudio (stubbed here).
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

/** WebAudio stub: counts created nodes and oscillator frequencies, plays nothing. */
class FakeParam {
  value = 0;
  setValueAtTime() {
    return this;
  }
  linearRampToValueAtTime() {
    return this;
  }
  exponentialRampToValueAtTime() {
    return this;
  }
}
const made: string[] = [];
const freqs: number[] = [];
const gains: FakeParam[] = [];
class FakeNode {
  connect(n: unknown) {
    return n;
  }
}
class FakeCtx {
  state = "running";
  currentTime = 0;
  sampleRate = 8000;
  destination = new FakeNode();
  createOscillator() {
    made.push("osc");
    const f = new FakeParam();
    const o = Object.assign(new FakeNode(), {
      type: "",
      frequency: f,
      detune: new FakeParam(),
      start() {
        freqs.push(f.value);
      },
      stop() {},
    });
    return o;
  }
  createGain() {
    made.push("gain");
    const g = new FakeParam();
    gains.push(g);
    return Object.assign(new FakeNode(), { gain: g });
  }
  createConvolver() {
    made.push("convolver");
    return Object.assign(new FakeNode(), { buffer: null });
  }
  createDynamicsCompressor() {
    made.push("compressor");
    return Object.assign(new FakeNode(), {
      threshold: new FakeParam(),
      ratio: new FakeParam(),
      attack: new FakeParam(),
    });
  }
  createDelay() {
    made.push("delay");
    return Object.assign(new FakeNode(), { delayTime: new FakeParam() });
  }
  createStereoPanner() {
    made.push("panner");
    return Object.assign(new FakeNode(), { pan: new FakeParam() });
  }
  createBiquadFilter() {
    made.push("filter");
    return Object.assign(new FakeNode(), { type: "", frequency: new FakeParam(), Q: new FakeParam() });
  }
  createBufferSource() {
    made.push("source");
    return Object.assign(new FakeNode(), { buffer: null, start() {} });
  }
  createWaveShaper() {
    made.push("shaper");
    return Object.assign(new FakeNode(), { curve: null });
  }
  createBuffer(ch: number, len: number) {
    const d = Array.from({ length: ch }, () => new Float32Array(len));
    return { getChannelData: (i: number) => d[i] };
  }
  async resume() {}
}
vi.stubGlobal("AudioContext", FakeCtx);
const { playSound, resolveSound, soundSetting, SOUND_PRESETS } = await import("./sounds");

beforeEach(() => {
  made.length = 0;
  freqs.length = 0;
  gains.length = 0;
});
afterEach(() => {
  delete document.documentElement.dataset.style;
});

describe("theme sound", () => {
  it("unset means 'Theme sound'; an explicit choice is kept", () => {
    expect(soundSetting(undefined)).toBe("theme");
    expect(soundSetting("")).toBe("theme");
    expect(soundSetting("chime")).toBe("chime");
    expect(soundSetting("custom:abc")).toBe("custom:abc");
    expect(SOUND_PRESETS[0]).toBe("theme");
  });

  it("in Cathedral: notification is bells, agent is organ, reminder is tower clock", () => {
    expect(resolveSound("theme", "notify", "cathedral")).toBe("cathedralBells");
    expect(resolveSound("theme", "agent", "cathedral")).toBe("organ");
    expect(resolveSound("theme", "reminder", "cathedral")).toBe("clockTower");
  });

  it.each(["a", "b", "c", "cyber", "diesel", "matrix", "glass", undefined])(
    "style %s without its own sounds plays the former defaults",
    (style) => {
      expect(resolveSound("theme", "notify", style)).toBe("double");
      expect(resolveSound("theme", "agent", style)).toBe("soft");
      expect(resolveSound("theme", "reminder", style)).toBe("chime");
    },
  );

  it("an explicit choice does not depend on the style", () => {
    expect(resolveSound("organ", "notify", "a")).toBe("organ");
    expect(resolveSound("bell", "agent", "cathedral")).toBe("bell");
  });
});

describe("playback", () => {
  it("theme sound without an explicit style uses the window style: Cathedral synthesizes bells with hall echo", async () => {
    document.documentElement.dataset.style = "cathedral";
    await playSound("theme", 0.7, "notify");
    expect(made).toContain("convolver");
    expect(made).toContain("compressor");
    // Three bells: fundamentals 329.6 / 261.6 / 196 Hz (overtone 1 is a slightly detuned pair).
    for (const f of [329.6, 261.6, 196]) expect(freqs.some((x) => Math.abs(x - f) < 1)).toBe(true);
  });

  it("a regular style plays the former 'Double' without echo", async () => {
    await playSound("theme", 0.7, "notify", "a");
    expect(made).not.toContain("convolver");
    expect(freqs).toEqual([988, 988]);
  });

  it("volume 0 and 'No sound' are silent", async () => {
    await playSound("theme", 0, "notify", "cathedral");
    await playSound("none", 1, "notify", "cathedral");
    expect(made).toEqual([]);
  });

  it("Cathedral volume is moderate and follows the slider", async () => {
    await playSound("organ", 0.4, "agent", "a");
    // The first gain node is the master: 0.5 × slider volume.
    expect(gains[0].value).toBeCloseTo(0.2);
  });
});

describe("Heraldic", () => {
  it("theme sound: notification is crystal chime, agent is celesta, reminder is pocket watch", () => {
    expect(resolveSound("theme", "notify", "heraldic")).toBe("crystalChime");
    expect(resolveSound("theme", "agent", "heraldic")).toBe("celesta");
    expect(resolveSound("theme", "reminder", "heraldic")).toBe("pocketWatch");
  });

  it("Heraldic sounds can be chosen explicitly in any style", () => {
    for (const id of ["crystalChime", "celesta", "pocketWatch"] as const) {
      expect(SOUND_PRESETS).toContain(id);
      expect(resolveSound(id, "notify", "a")).toBe(id);
    }
  });

  it("crystal chime: E6 and B6 with glassy overtones, warm piano E5 below, small-room echo", async () => {
    await playSound("theme", 0.7, "notify", "heraldic");
    expect(made).toContain("convolver");
    expect(made).toContain("compressor");
    for (const f of [1318.5, 1318.5 * 2.76, 1975.5, 659.25])
      expect(
        freqs.some((x) => Math.abs(x - f) < 1),
        String(f),
      ).toBe(true);
  });

  it("celesta: major arpeggio C–E–G–C, notes in turn from bottom to top", async () => {
    await playSound("celesta", 0.7, "agent", "a");
    // Each note is three tones (fundamental, fourth and second harmonics); fundamentals come first.
    expect([0, 3, 6, 9].map((i) => freqs[i])).toEqual([523.25, 659.25, 783.99, 1046.5]);
  });

  it("pocket watch: two notes, G then E", async () => {
    await playSound("theme", 0.7, "reminder", "heraldic");
    const g = freqs.indexOf(1567.98),
      e = freqs.indexOf(1318.51);
    expect(g).toBeGreaterThanOrEqual(0);
    expect(e).toBeGreaterThan(g);
  });

  it("volume is moderate and follows the slider; 0 is silent", async () => {
    await playSound("crystalChime", 0.4, "notify", "a");
    // The first gain node is the master: 0.55 × slider volume.
    expect(gains[0].value).toBeCloseTo(0.22);
    made.length = 0;
    await playSound("pocketWatch", 0, "reminder", "heraldic");
    expect(made).toEqual([]);
  });
});

describe("Grimoire", () => {
  it("theme sound: notification is singing bowl, agent is page and choir, reminder is quill and bell", () => {
    expect(resolveSound("theme", "notify", "grimoire")).toBe("singingBowl");
    expect(resolveSound("theme", "agent", "grimoire")).toBe("pageChoir");
    expect(resolveSound("theme", "reminder", "grimoire")).toBe("quillChime");
  });

  it("all five Grimoire sounds (including seal and cracked gong) can be chosen explicitly in any style", () => {
    for (const id of ["singingBowl", "quillChime", "pageChoir", "waxSeal", "crackedGong"] as const) {
      expect(SOUND_PRESETS).toContain(id);
      expect(resolveSound(id, "notify", "a")).toBe(id);
    }
  });

  it("singing bowl: fundamental A2 with beating (a detuned pair) and a glass harmonica above, in the dark library echo", async () => {
    await playSound("theme", 0.7, "notify", "grimoire");
    expect(made).toContain("convolver");
    expect(made).toContain("compressor");
    expect(freqs.some((x) => Math.abs(x - 109.76) < 0.01)).toBe(true);
    expect(freqs.some((x) => Math.abs(x - 110.24) < 0.01)).toBe(true);
    for (const f of [146.8, 220, 277.2, 349.2]) expect(freqs).toContain(f);
  });

  it("page and choir: page rustle (filtered noise), then a D–A–D–F♯ choir of three detuned voices with vibrato", async () => {
    await playSound("pageChoir", 0.7, "agent", "a");
    expect(made).toContain("source");
    for (const f of [146.8, 220, 293.7, 370]) expect(freqs.filter((x) => x === f).length).toBeGreaterThanOrEqual(3);
  });

  it("quill and bell: three quill strokes, then a G3 bell", async () => {
    await playSound("theme", 0.7, "reminder", "grimoire");
    expect(made.filter((x) => x === "source").length).toBe(3);
    expect(freqs.some((x) => Math.abs(x - 196) < 0.5)).toBe(true);
  });

  it("the cracked gong overdrives an overtone; the seal is a dull 120 Hz thud", async () => {
    await playSound("crackedGong", 0.7, "notify", "a");
    expect(made).toContain("shaper");
    freqs.length = 0;
    await playSound("waxSeal", 0.7, "notify", "a");
    expect(freqs).toContain(120);
  });

  it("volume is moderate and follows the slider; 0 is silent", async () => {
    await playSound("singingBowl", 0.4, "notify", "a");
    // The first gain node is the master: 0.55 × slider volume.
    expect(gains[0].value).toBeCloseTo(0.22);
    made.length = 0;
    await playSound("quillChime", 0, "reminder", "grimoire");
    expect(made).toEqual([]);
  });
});

describe("Ice Citadel", () => {
  it("theme sound: notification is ice bells, agent is aurora pad, reminder is cracking ice and a distant horn", () => {
    expect(resolveSound("theme", "notify", "citadel")).toBe("iceBells");
    expect(resolveSound("theme", "agent", "citadel")).toBe("auroraPad");
    expect(resolveSound("theme", "reminder", "citadel")).toBe("iceHorn");
  });

  it("all five Citadel sounds (including ice pick and groaning ice) can be chosen explicitly in any style", () => {
    for (const id of ["iceBells", "auroraPad", "iceHorn", "icePick", "iceGroan"] as const) {
      expect(SOUND_PRESETS).toContain(id);
      expect(resolveSound(id, "notify", "a")).toBe(id);
    }
  });

  it("ice bells: inharmonic glassy C7 overtones (×2.76) in detuned pairs, panned left to right, in a pre-delayed cave echo", async () => {
    await playSound("theme", 0.7, "notify", "citadel");
    for (const n of ["convolver", "compressor", "delay", "panner"]) expect(made).toContain(n);
    expect(freqs.some((x) => Math.abs(x - 2093 * 0.9988) < 0.01)).toBe(true);
    expect(freqs.some((x) => Math.abs(x - 2093 * 1.0012) < 0.01)).toBe(true);
    expect(freqs.some((x) => Math.abs(x - 2093 * 2.76 * 1.0024) < 0.05)).toBe(true);
  });

  it("aurora pad: six voices D3–E5, each three detuned sines, with three quiet bells above", async () => {
    await playSound("theme", 0.7, "agent", "citadel");
    for (const f of [146.8, 220, 329.6, 370, 554.4, 659.3]) expect(freqs.filter((x) => x === f).length).toBe(3);
    expect(freqs.some((x) => Math.abs(x - 1760 * 0.9988) < 0.01)).toBe(true);
  });

  it("crackle and horn: nine ice clicks and a creak (filtered noise), then four horn voices", async () => {
    await playSound("theme", 0.7, "reminder", "citadel");
    expect(made.filter((x) => x === "source").length).toBe(10);
    expect(made.filter((x) => x === "osc").length).toBe(4);
  });

  it("ice pick is short and dry (one tone and a click); groaning ice is noise and a trembling drone", async () => {
    await playSound("icePick", 0.7, "notify", "a");
    expect(made.filter((x) => x === "osc").length).toBe(1);
    expect(made.filter((x) => x === "source").length).toBe(1);
    made.length = 0;
    await playSound("iceGroan", 0.7, "notify", "a");
    expect(made.filter((x) => x === "source").length).toBe(2);
    expect(made.filter((x) => x === "osc").length).toBe(4);
  });

  it("volume is moderate and follows the slider; 0 is silent", async () => {
    await playSound("iceBells", 0.5, "notify", "a");
    // The first gain node is the master: 0.6 × slider volume.
    expect(gains[0].value).toBeCloseTo(0.3);
    made.length = 0;
    await playSound("auroraPad", 0, "agent", "citadel");
    expect(made).toEqual([]);
  });
});

describe("Winter Forest", () => {
  afterEach(() => {
    delete document.documentElement.dataset.mood;
  });

  it("theme sound: notification is a gust of wind, agent is a quiet low chime, reminder is crunching snow and a small bell", () => {
    expect(resolveSound("theme", "notify", "winter")).toBe("winterWind");
    expect(resolveSound("theme", "agent", "winter")).toBe("winterChime");
    expect(resolveSound("theme", "reminder", "winter")).toBe("snowBell");
    for (const id of ["winterWind", "snowBell", "winterChime"] as const) expect(SOUND_PRESETS).toContain(id);
  });

  it("gust of wind is only filtered noise, in the forest echo, panned left to right", async () => {
    await playSound("theme", 0.7, "notify", "winter");
    expect(made.filter((x) => x === "osc").length).toBe(0);
    for (const n of ["source", "convolver", "compressor", "panner"]) expect(made).toContain(n);
  });

  it("crunching snow and bell: two steps (7 bursts each plus the step body), then bell notes G6 and E6", async () => {
    await playSound("theme", 0.7, "reminder", "winter");
    expect(made.filter((x) => x === "source").length).toBe(16);
    expect(freqs).toContain(1568);
    expect(freqs).toContain(1318.5);
  });

  it("the mood changes the sound: Dusk is lower and quieter, Frost is higher", async () => {
    await playSound("theme", 0.7, "agent", "winter");
    const near = (f: number) => freqs.some((x) => Math.abs(x - f) < 1);
    expect(near(392)).toBe(true);
    const fog = gains[0].value;
    freqs.length = 0;
    gains.length = 0;
    made.length = 0;
    document.documentElement.dataset.mood = "dusk";
    await playSound("theme", 0.7, "agent", "winter");
    expect(near(392)).toBe(false);
    expect(near(392 * 0.84)).toBe(true);
    expect(gains[0].value).toBeLessThan(fog);
    freqs.length = 0;
    document.documentElement.dataset.mood = "frost";
    await playSound("theme", 0.7, "agent", "winter");
    expect(near(392 * 1.12)).toBe(true);
  });

  it("volume as in other themes (0.55 × slider); 0 is silent", async () => {
    await playSound("winterWind", 0.5, "notify", "a");
    expect(gains[0].value).toBeCloseTo(0.275);
    made.length = 0;
    await playSound("winterChime", 0, "agent", "winter");
    expect(made).toEqual([]);
  });
});

describe("Demon Hunter", () => {
  it("theme sound: notification is a drawn blade, agent is a night chant, reminder is a distant bell", () => {
    expect(resolveSound("theme", "notify", "hunter")).toBe("bladeDraw");
    expect(resolveSound("theme", "agent", "hunter")).toBe("nightChant");
    expect(resolveSound("theme", "reminder", "hunter")).toBe("huntBell");
    for (const id of ["bladeDraw", "huntBell", "nightChant"] as const) expect(SOUND_PRESETS).toContain(id);
  });

  it("the three sounds differ: steel is noise and ringing, the chant is six voices, the bell strikes twice", async () => {
    await playSound("theme", 0.7, "notify", "hunter");
    expect(made).toContain("source");
    expect(freqs.some((f) => Math.abs(f - 620) < 1)).toBe(true);
    made.length = 0;
    await playSound("theme", 0.7, "agent", "hunter");
    // Six voices and a drum.
    expect(made.filter((x) => x === "osc").length).toBe(7);
    freqs.length = 0;
    await playSound("theme", 0.7, "reminder", "hunter");
    // Each partial is a slightly detuned pair, so one strike has two voices near 147 Hz.
    expect(freqs.filter((f) => Math.abs(f - 147) < 0.5).length).toBe(4);
  });

  it("the thunder of victory opens from minor to major: F in the first chord, F sharp in the second", async () => {
    expect(SOUND_PRESETS).toContain("huntTriumph");
    await playSound("huntTriumph", 0.7, "notify", "hunter");
    expect(freqs.indexOf(174.6)).toBeGreaterThan(-1);
    expect(freqs.indexOf(370)).toBeGreaterThan(freqs.lastIndexOf(174.6));
  });

  it("0 is silent", async () => {
    await playSound("nightChant", 0, "agent", "hunter");
    expect(made).toEqual([]);
  });
});
