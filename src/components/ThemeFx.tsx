// Background effects of themed styles: decoration only, beneath all content, no clicks and no text for
// screen readers. Strength is --fx; with effects off (disabled, reduced motion, plain style) nothing is drawn.
// Each theme has its own set of layers; styles live in src/theme/<theme>.css.
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { useT } from "../i18n";
import { citadelArtCss } from "../theme/citadelArt";
import { grimoireArtCss } from "../theme/grimoireArt";
import { onDone } from "../api/done";
import { playSound } from "../lib/sounds";
import { hunterArtCss } from "../theme/hunterArt";
import { THEMED, winterMood, type StyleId } from "../theme/tokens";
import { rasterizeAll } from "../theme/artRaster";
import { svgVars, winterArtSources, winterVarsCss } from "../theme/winterArt";
import { useApp } from "../state/app";

const HEX = "7F A3 0C E9 4B 11 D2 6A F0 3E 9C 58 B7 02 CA 7D 1F 84 E6 C4 19 AE 72 0B 5D F3 88 26";
const WORDS = "SYS:OK  NODE-07  AGENT  SYNC  415ms  WAIT  TOKEN  LINK  0x3F9A  FLOW  RUN";
const CYBER_RAIN = [
  { left: "7%", dur: "9s", delay: "-2s", text: HEX, alt: false },
  { left: "38%", dur: "13s", delay: "-7s", text: WORDS, alt: true },
  { left: "71%", dur: "11s", delay: "-4s", text: HEX, alt: false },
  { left: "93%", dur: "15s", delay: "-10s", text: WORDS, alt: false },
];
// Only glyphs present in the bundled JetBrains Mono (Latin, Cyrillic, digits); anything else renders as boxes.
const GLYPHS = "0123456789ABCDEFXZЖЩЮЯЇҐЄДФШ#$%&*+<>=:";

/** Matrix "rain" columns: deterministic (no Math.random) so the screen does not jump on re-render. */
export function matrixColumns(n: number) {
  return Array.from({ length: n }, (_, i) => {
    const r = (k: number) => (((i + 1) * 9301 + k * 49297) % 233280) / 233280;
    const len = 10 + Math.floor(r(1) * 16);
    const text = Array.from({ length: len }, (_, j) => GLYPHS[Math.floor((i * 31 + j * 17) % GLYPHS.length)]).join("");
    return {
      left: `${(i * 100) / n + r(2) * 2}%`,
      size: [12, 13, 14, 15, 16, 18][Math.floor(r(3) * 6)],
      dur: `${(4 + r(4) * 7).toFixed(1)}s`,
      delay: `-${(r(5) * 10).toFixed(1)}s`,
      text,
      head: GLYPHS[i % GLYPHS.length],
    };
  });
}

/** Window focused and visible sets `data-active` on <html>; otherwise animations are paused (fx.css). */
export function useActiveWindow() {
  useEffect(() => {
    const root = document.documentElement;
    const set = () => {
      root.dataset.active = document.hasFocus() && document.visibilityState === "visible" ? "1" : "0";
    };
    set();
    window.addEventListener("focus", set);
    window.addEventListener("blur", set);
    document.addEventListener("visibilitychange", set);
    return () => {
      window.removeEventListener("focus", set);
      window.removeEventListener("blur", set);
      document.removeEventListener("visibilitychange", set);
    };
  }, []);
}

/**
 * Cursor-following light (Frosted Glass): at most once per frame, moves only the highlight itself (transform). CSS
 * variables on <html> would recompute styles for the whole window on every mouse move, which lags in WebKitGTK.
 */
function usePointerLight(on: boolean) {
  useEffect(() => {
    if (!on) return;
    let frame = 0;
    const move = (e: PointerEvent) => {
      if (frame) return;
      frame = requestAnimationFrame(() => {
        frame = 0;
        const glow = document.querySelector<HTMLElement>(".theme-fx .lg-glow");
        if (glow) glow.style.transform = `translate(${e.clientX}px, ${e.clientY}px)`;
      });
    };
    window.addEventListener("pointermove", move, { passive: true });
    return () => {
      window.removeEventListener("pointermove", move);
      cancelAnimationFrame(frame);
    };
  }, [on]);
}

function Cyber() {
  return (
    <>
      <div className="cy-lines" />
      {CYBER_RAIN.map((r) => (
        <span
          key={r.left}
          className={r.alt ? "cy-rain alt" : "cy-rain"}
          style={{ left: r.left, animationDuration: r.dur, animationDelay: r.delay }}
        >
          {r.text}
        </span>
      ))}
      <div className="cy-scan" />
      <div className="cy-flare" />
    </>
  );
}

function Diesel() {
  return (
    <>
      <div className="dz-disc" />
      <div className="dz-beam" />
    </>
  );
}

function Matrix() {
  const cols = useMemo(() => matrixColumns(28), []);
  return (
    <>
      {cols.map((c) => (
        <span
          key={c.left}
          className="mx-rain"
          style={{ left: c.left, fontSize: c.size, animationDuration: c.dur, animationDelay: c.delay }}
        >
          {c.text}
          <b>{c.head}</b>
        </span>
      ))}
    </>
  );
}

function Glass() {
  return (
    <>
      <div className="lg-blob" style={{ left: "5%", top: "-10%", width: 620, height: 520 }} />
      <div className="lg-blob tint" style={{ right: "-8%", bottom: "-12%", width: 700, height: 600 }} />
      <div className="lg-blob" style={{ left: "40%", top: "45%", width: 420, height: 380, animationDelay: "-9s" }} />
      <div className="lg-glow" />
    </>
  );
}

/** Cathedral embers: deterministic (no Math.random), slowly rise and fade; only transform and opacity. */
export function cathedralEmbers(n: number) {
  return Array.from({ length: n }, (_, i) => {
    const r = (k: number) => (((i + 3) * 7919 + k * 104729) % 1000) / 1000;
    return {
      left: `${(r(1) * 96 + 2).toFixed(1)}%`,
      top: `${(40 + r(2) * 58).toFixed(1)}%`,
      dx: `${Math.round(r(3) * 100 - 50)}px`,
      dur: `${(16 + r(4) * 14).toFixed(1)}s`,
      delay: `-${(r(5) * 28).toFixed(1)}s`,
      small: r(6) > 0.55,
    };
  });
}

/** Toothed gear: outline as a single path so it renders with one fill. */
function gearPath(teeth: number, r: number, tooth: number) {
  const pts: string[] = [];
  for (let i = 0; i < teeth * 4; i++) {
    const a = (i / (teeth * 4)) * Math.PI * 2;
    const rr = i % 4 === 1 || i % 4 === 2 ? r + tooth : r;
    pts.push(`${(Math.cos(a) * rr).toFixed(1)} ${(Math.sin(a) * rr).toFixed(1)}`);
  }
  return `M${pts.join(" L")}Z M${r * 0.22} 0 A${r * 0.22} ${r * 0.22} 0 1 0 ${-r * 0.22} 0 A${r * 0.22} ${r * 0.22} 0 1 0 ${r * 0.22} 0Z`;
}
const GEAR = gearPath(16, 43, 6);

/** Cathedral: beneath content, slow mechanism gears; above content (separate layer, no clicks), moonbeams through
 *  stained glass, embers, low fog and a vignette. Embers and fog toggle separately ("Particles", "Fog" settings). */
function Cathedral() {
  return (
    <>
      <svg className="ct-gear" viewBox="-52 -52 104 104" style={{ left: -120, top: 240, width: 420, height: 420 }}>
        <path d={GEAR} fillRule="evenodd" />
      </svg>
      <svg className="ct-gear rev" viewBox="-52 -52 104 104" style={{ right: -90, top: -80, width: 300, height: 300 }}>
        <path d={GEAR} fillRule="evenodd" />
      </svg>
      <svg
        className="ct-gear"
        viewBox="-52 -52 104 104"
        style={{ right: 180, bottom: -160, width: 360, height: 360, animationDuration: "160s" }}
      >
        <path d={GEAR} fillRule="evenodd" />
      </svg>
    </>
  );
}

function CathedralOver() {
  const { appearance } = useApp();
  const embers = useMemo(() => cathedralEmbers(14), []);
  return (
    <>
      <div className="ct-rays">
        <i className="r1" />
        <i className="r2" />
        <i className="r3" />
      </div>
      {appearance.fog && (
        <div className="ct-mist" data-testid="ct-mist">
          <i />
          <i />
        </div>
      )}
      {appearance.particles && (
        <div className="ct-embers" data-testid="ct-embers">
          {embers.map((e, i) => (
            <i
              key={i}
              className={e.small ? "s" : undefined}
              style={{
                left: e.left,
                top: e.top,
                animationDuration: e.dur,
                animationDelay: e.delay,
                ["--dx" as string]: e.dx,
              }}
            />
          ))}
        </div>
      )}
      <div className="ct-vign" />
    </>
  );
}

/** Grimoire dust motes (visible only in the candlelight): deterministic, slowly drifting; only transform and opacity. */
export function grimoireMotes(n: number) {
  return Array.from({ length: n }, (_, i) => {
    const r = (k: number) => (((i + 5) * 6151 + k * 92821) % 1000) / 1000;
    return {
      left: `${(r(1) * 98 + 1).toFixed(1)}%`,
      top: `${(r(2) * 96 + 2).toFixed(1)}%`,
      size: 2 + Math.floor(r(3) * 3),
      dx: `${Math.round(r(4) * 80 - 40)}px`,
      dy: `${-Math.round(24 + r(5) * 48)}px`,
      dur: `${(10 + r(6) * 11).toFixed(1)}s`,
      delay: `-${(r(7) * 20).toFixed(1)}s`,
    };
  });
}

/** Grimoire beneath content: vignette (darker window edges, like a candlelit library). */
function Grimoire() {
  return <div className="gr-vign" />;
}

/** Grimoire above content: candlelight. Two pre-rendered layers, a masked "light window" and a glow; only transform
 *  (useCandle) moves them with the cursor, while the inner filigree/embossing layer is shifted back, so the pattern
 *  stays put and the light travels over it. Dust motes live in the same layer and show only in the light. */
function GrimoireOver() {
  const { appearance } = useApp();
  const motes = useMemo(() => grimoireMotes(28), []);
  if (!appearance.candle) return null;
  return (
    <>
      <div className="gr-cdl gr-mv" data-testid="gr-candle">
        <div className="gr-cdl-i">
          <div className="gr-tex" />
          {appearance.particles && (
            <div className="gr-motes" data-testid="gr-motes">
              {motes.map((m, i) => (
                <i
                  key={i}
                  style={{
                    left: m.left,
                    top: m.top,
                    width: m.size,
                    height: m.size,
                    animationDuration: m.dur,
                    animationDelay: m.delay,
                    ["--dx" as string]: m.dx,
                    ["--dy" as string]: m.dy,
                  }}
                />
              ))}
            </div>
          )}
        </div>
      </div>
      <div className="gr-glow gr-mv">
        <i />
        <i />
      </div>
    </>
  );
}

/** Radius of the candle's "light window", px (layer is 2R × 2R). */
export const CANDLE_R = 280;

/** Cursor-following candlelight (Grimoire, Demon Hunter): the target is the cursor, the light eases toward it (16 % of the distance
 *  per frame). At most one requestAnimationFrame per frame; frames stop once the light reaches the cursor. Only the
 *  layers move (transform), no CSS variables on <html>; otherwise WebKitGTK recomputes styles for the whole window. */
export function useCandle(on: boolean) {
  useEffect(() => {
    if (!on) return;
    let cx = window.innerWidth * 0.42,
      cy = window.innerHeight * 0.36,
      tx = cx,
      ty = cy,
      raf = 0;
    const paint = () => {
      const a = `translate3d(${(cx - CANDLE_R).toFixed(1)}px, ${(cy - CANDLE_R).toFixed(1)}px, 0)`;
      const b = `translate3d(${(CANDLE_R - cx).toFixed(1)}px, ${(CANDLE_R - cy).toFixed(1)}px, 0)`;
      document.querySelectorAll<HTMLElement>(".theme-fx .gr-mv").forEach((n) => {
        n.style.transform = a;
      });
      const inner = document.querySelector<HTMLElement>(".theme-fx .gr-cdl-i");
      if (inner) inner.style.transform = b;
    };
    const tick = () => {
      raf = 0;
      const dx = tx - cx,
        dy = ty - cy;
      cx += dx * 0.16;
      cy += dy * 0.16;
      paint();
      if (Math.abs(dx) + Math.abs(dy) > 0.4) raf = requestAnimationFrame(tick);
    };
    const move = (e: PointerEvent) => {
      if (document.documentElement.dataset.active === "0") return;
      tx = e.clientX;
      ty = e.clientY;
      if (!raf) raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(() => {
      raf = 0;
      paint();
    });
    window.addEventListener("pointermove", move, { passive: true });
    return () => {
      window.removeEventListener("pointermove", move);
      cancelAnimationFrame(raf);
    };
  }, [on]);
}

/** Grimoire artwork (sigils, corners, seal) as CSS variables in a single <style> once the style is on (even without
 *  effects): corner silver depends on the theme, the gem on the accent, so the style text is rewritten when they change. */
export function useGrimoireArt(on: boolean, gem: string) {
  useEffect(() => {
    if (!on) return;
    const root = document.documentElement;
    let el = document.getElementById("gr-art") as HTMLStyleElement | null;
    if (!el) {
      el = document.createElement("style");
      el.id = "gr-art";
      document.head.appendChild(el);
    }
    const style = el;
    let last = "";
    const write = () => {
      const mode = root.dataset.mode === "light" ? "light" : "dark";
      const key = `${mode}|${gem}`;
      if (key === last) return;
      last = key;
      style.textContent = grimoireArtCss(mode, gem);
    };
    write();
    const mo = new MutationObserver(write);
    mo.observe(root, { attributes: true, attributeFilter: ["data-mode"] });
    return () => mo.disconnect();
  }, [on, gem]);
}

/** "Send" seal (Grimoire, Demon Hunter): on press, a stamp and glyph glow; the marker clears itself. */
function useSealStamp(on: boolean) {
  useEffect(() => {
    if (!on) return;
    const timers = new Set<number>();
    const click = (e: MouseEvent) => {
      const b = (e.target as Element | null)?.closest?.<HTMLElement>(".composer-send");
      if (!b || (b as HTMLButtonElement).disabled) return;
      delete b.dataset.stamp;
      void b.offsetWidth; // restart the animation on a repeated press
      b.dataset.stamp = "1";
      const id = window.setTimeout(() => {
        delete b.dataset.stamp;
        timers.delete(id);
      }, 1400);
      timers.add(id);
    };
    document.addEventListener("click", click, true);
    return () => {
      document.removeEventListener("click", click, true);
      for (const id of timers) clearTimeout(id);
    };
  }, [on]);
}

/** Citadel snow and ice dust: deterministic, each flake falls along its own path (transform only). */
export function citadelSnow(n: number) {
  return Array.from({ length: n }, (_, i) => {
    const r = (k: number) => (((i + 3) * 7919 + k * 104729) % 1000) / 1000;
    const kind = r(3) < 0.18 ? "b" : r(3) > 0.62 ? "s" : "";
    return {
      kind,
      left: `${(r(1) * 100).toFixed(1)}%`,
      dx: `${Math.round(r(4) * 120 - 60)}px`,
      dy: `${Math.round(960 + r(5) * 160)}px`,
      dur: `${(kind === "b" ? 16 : kind === "s" ? 30 : 22) + Math.round(r(6) * 14)}s`,
      delay: `-${(r(7) * 40).toFixed(1)}s`,
    };
  });
}

/** Sparkles on the ice (stars that flash and fade): positions and delays are deterministic. */
export function citadelSparks(n: number) {
  return Array.from({ length: n }, (_, i) => {
    const r = (k: number) => (((i + 11) * 4241 + k * 60013) % 1000) / 1000;
    return {
      left: `${(4 + r(1) * 92).toFixed(1)}%`,
      top: `${(6 + r(2) * 86).toFixed(1)}%`,
      delay: `-${(r(3) * 7).toFixed(1)}s`,
      dur: `${(6 + r(4) * 5).toFixed(1)}s`,
    };
  });
}

/** Citadel beneath content: three aurora curtains as pre-rendered images (blur baked into the SVG), only slowly
 *  shifted, stretched and cross-faded; the "Polar day" halo; a vignette. */
function Citadel() {
  const { appearance } = useApp();
  return (
    <>
      {appearance.aurora && (
        <div className="ic-aurora" data-testid="ic-aurora">
          <i className="c1" />
          <i className="c2" />
          <i className="c3" />
        </div>
      )}
      {appearance.aurora && <div className="ic-halo" />}
      <div className="ic-vign" />
    </>
  );
}

/** Citadel above content: snow, ice dust and sparkles (the "Particles" toggle). */
function CitadelOver() {
  const { appearance } = useApp();
  const snow = useMemo(() => citadelSnow(42), []);
  const sparks = useMemo(() => citadelSparks(7), []);
  if (!appearance.particles) return null;
  return (
    <>
      <div className="ic-snow" data-testid="ic-snow">
        {snow.map((s, i) => (
          <i
            key={i}
            className={s.kind || undefined}
            style={{
              left: s.left,
              top: 0,
              animationDuration: s.dur,
              animationDelay: s.delay,
              ["--dx" as string]: s.dx,
              ["--dy" as string]: s.dy,
            }}
          />
        ))}
      </div>
      {sparks.map((s, i) => (
        <span
          key={i}
          className="ic-spark"
          style={{ left: s.left, top: s.top, animationDelay: s.delay, animationDuration: s.dur }}
        />
      ))}
    </>
  );
}

/** Citadel artwork, same as Grimoire: a single <style>, rewritten only when the theme or accent changes. */
export function useCitadelArt(on: boolean, gem: string) {
  useEffect(() => {
    if (!on) return;
    const root = document.documentElement;
    let el = document.getElementById("ic-art") as HTMLStyleElement | null;
    if (!el) {
      el = document.createElement("style");
      el.id = "ic-art";
      document.head.appendChild(el);
    }
    const style = el;
    let last = "";
    const write = () => {
      const mode = root.dataset.mode === "light" ? "light" : "dark";
      const key = `${mode}|${gem}`;
      if (key === last) return;
      last = key;
      style.textContent = citadelArtCss(mode, gem);
    };
    write();
    const mo = new MutationObserver(write);
    mo.observe(root, { attributes: true, attributeFilter: ["data-mode"] });
    return () => mo.disconnect();
  }, [on, gem]);
}

/** Idle time after which frost grows in card corners, ms. */
export const FROST_IDLE_MS = 45_000;

/** Frost (Citadel): after FROST_IDLE_MS of inactivity in a focused window, `data-idle="1"` is set on <html> and frost
 *  slowly grows (via a CSS transition); the first action clears the marker. The attribute changes twice per cycle,
 *  not on every mouse move: we check whether it is set and only then remove it. */
export function useIdleFrost(on: boolean) {
  useEffect(() => {
    const root = document.documentElement;
    if (!on) {
      delete root.dataset.idle;
      return;
    }
    let timer = 0;
    const arm = () => {
      clearTimeout(timer);
      timer = window.setTimeout(() => {
        if (root.dataset.active !== "0") root.dataset.idle = "1";
        else arm();
      }, FROST_IDLE_MS);
    };
    const wake = () => {
      if (root.dataset.idle) delete root.dataset.idle;
      arm();
    };
    const evs = ["pointermove", "pointerdown", "keydown", "wheel"] as const;
    for (const e of evs) window.addEventListener(e, wake, { passive: true, capture: true });
    arm();
    return () => {
      clearTimeout(timer);
      for (const e of evs) window.removeEventListener(e, wake, { capture: true });
      delete root.dataset.idle;
    };
  }, [on]);
}

/** Ice crack from the press point on the primary button (Citadel): in one frame we set the point (--cx/--cy on the
 *  button itself) and an a/b marker (alternating, so a repeated press restarts the animation); the marker clears itself. */
export function useIceCrack(on: boolean) {
  useEffect(() => {
    if (!on) return;
    let raf = 0;
    const timers = new Map<HTMLElement, number>();
    const down = (e: PointerEvent) => {
      const b = (e.target as Element | null)?.closest?.<HTMLElement>(".btn.primary");
      if (!b || (b as HTMLButtonElement).disabled || raf) return;
      const { clientX, clientY } = e;
      raf = requestAnimationFrame(() => {
        raf = 0;
        const r = b.getBoundingClientRect();
        b.style.setProperty("--cx", `${Math.round(clientX - r.left)}px`);
        b.style.setProperty("--cy", `${Math.round(clientY - r.top)}px`);
        b.dataset.crack = b.dataset.crack === "a" ? "b" : "a";
        clearTimeout(timers.get(b));
        timers.set(
          b,
          window.setTimeout(() => {
            delete b.dataset.crack;
            timers.delete(b);
          }, 1800),
        );
      });
    };
    document.addEventListener("pointerdown", down, true);
    return () => {
      document.removeEventListener("pointerdown", down, true);
      cancelAnimationFrame(raf);
      for (const id of timers.values()) clearTimeout(id);
    };
  }, [on]);
}

/** Winter Forest light snow: deterministic, each flake falls slowly along its own path with slight drift
 *  (transform only). Sparser and slower than Citadel: "light but gloomy". */
export function winterSnow(n: number) {
  return Array.from({ length: n }, (_, i) => {
    const r = (k: number) => (((i + 7) * 6007 + k * 92353) % 1000) / 1000;
    const kind = r(3) < 0.15 ? "b" : r(3) > 0.6 ? "s" : "";
    return {
      kind,
      left: `${(r(1) * 100).toFixed(1)}%`,
      dx: `${Math.round(r(4) * 90 - 30)}px`,
      dy: `${Math.round(980 + r(5) * 140)}px`,
      dur: `${(kind === "b" ? 22 : kind === "s" ? 40 : 30) + Math.round(r(6) * 16)}s`,
      delay: `-${(r(7) * 50).toFixed(1)}s`,
    };
  });
}

/**
 * Winter Forest: two fog bands drift slowly between the trees, above the full background picture but below the near
 * trunks (separate `wf-near` layer, the same artwork as the background); light snow in the Fog and Dusk moods, none in
 * Frost. Card glass blurs all of this, so fog and snow drift under cards too.
 */
function Winter() {
  const { appearance } = useApp();
  const snow = useMemo(() => winterSnow(34), []);
  const mood = winterMood(appearance);
  return (
    <>
      {appearance.fog && <div className="wf-mist m1" data-testid="wf-mist" />}
      {appearance.fog && <div className="wf-mist m2" />}
      <div className="wf-near" />
      {appearance.particles && mood !== "frost" && (
        <div className="wf-snow" data-testid="wf-snow">
          {snow.map((s, i) => (
            <i
              key={i}
              className={s.kind || undefined}
              style={{
                left: s.left,
                animationDuration: s.dur,
                animationDelay: s.delay,
                ["--dx" as string]: s.dx,
                ["--dy" as string]: s.dy,
              }}
            />
          ))}
        </div>
      )}
    </>
  );
}

/** Winter Forest background pictures as CSS variables in a single <style> once the style is on (even without
 *  effects): the forest depends on mood and theme, so the style text is rewritten only when they change (data-mood
 *  and data-mode attributes on <html>). SVG first, then, when idle, a raster of the shown set (desktop or phone, artRaster.ts). */
export function useWinterArt(on: boolean) {
  useEffect(() => {
    if (!on) return;
    const root = document.documentElement;
    let el = document.getElementById("wf-art") as HTMLStyleElement | null;
    if (!el) {
      el = document.createElement("style");
      el.id = "wf-art";
      document.head.appendChild(el);
    }
    const style = el;
    let last = "";
    let blobs: string[] = [];
    const free = () => {
      for (const u of blobs) URL.revokeObjectURL(u);
      blobs = [];
    };
    const write = () => {
      const mode = root.dataset.mode === "light" ? "light" : "dark";
      const mood = root.dataset.mood === "frost" || root.dataset.mood === "dusk" ? root.dataset.mood : "fog";
      const key = `${mode}|${mood}`;
      if (key === last) return;
      last = key;
      const src = winterArtSources(mood, mode);
      const svg = svgVars(src);
      style.textContent = winterVarsCss(svg);
      free();
      const narrow = window.matchMedia?.("(max-width: 640px)").matches ?? false;
      const scr = narrow
        ? { w: window.innerWidth, h: window.innerHeight }
        : { w: window.screen?.width || window.innerWidth, h: window.screen?.height || window.innerHeight };
      void rasterizeAll(narrow ? src.phone : src.desk, scr, window.devicePixelRatio || 1, () => last === key).then(
        (urls) => {
          if (!urls || last !== key) return;
          blobs = Object.values(urls);
          style.textContent = winterVarsCss({
            ...svg,
            ...Object.fromEntries(Object.entries(urls).map(([k, u]) => [k, `url("${u}")`])),
          });
        },
      );
    };
    write();
    const mo = new MutationObserver(write);
    mo.observe(root, { attributes: true, attributeFilter: ["data-mode", "data-mood"] });
    return () => {
      mo.disconnect();
      last = "";
      free();
    };
  }, [on]);
}

/** Demon Hunter embers: golden motes and a few embers rise along the sides. Deterministic; only transform and opacity. */
export function hunterEmbers(n: number) {
  return Array.from({ length: n }, (_, i) => {
    const r = (k: number) => (((i + 7) * 5381 + k * 77041) % 1000) / 1000;
    const across = r(1) * 24;
    return {
      left: `${(i % 2 ? 99 - across : 1 + across).toFixed(1)}%`,
      size: 2 + Math.floor(r(2) * 4),
      dx: `${Math.round(r(3) * 120 - 60)}px`,
      dur: `${(9 + r(4) * 9).toFixed(1)}s`,
      delay: `-${(r(5) * 18).toFixed(1)}s`,
    };
  });
}

/** Demon Hunter beneath content: light behind the ruins, haze, the near ridge. The ridge belongs to the picture, so only
 *  the haze is a setting. */
function Hunter() {
  const { appearance } = useApp();
  const haze = appearance.fog && <div className="dh-smoke" data-testid="dh-smoke" />;
  return (
    <>
      <div className="dh-rays" />
      {haze}
      <div className="dh-near" />
      {haze}
    </>
  );
}

/** The system's own "reduce motion": styles.css stops every animation, and the inscription is nothing but one. */
const systemReducesMotion = () => window.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false;

/** How long the great inscription stays, ms (the animation in hunter.css has the same length). */
export const TRIUMPH_MS = 4200;

/** The great inscription: the style's name when it is entered, then every finished task, with a sound. In <body>, so that
 *  it stands above dialogs too: an event is often finished in one. */
function Triumph() {
  const t = useT();
  const { settings } = useApp();
  const [shown, setShown] = useState<{ n: number; done: boolean } | null>({ n: 0, done: false });
  // 0 — silent: "No sound" for notifications silences this too.
  const volume = useRef(0.7);
  useEffect(() => {
    const v = typeof settings.volume === "number" ? settings.volume : 0.7;
    volume.current = settings.notifySound === "none" ? 0 : v;
  }, [settings.volume, settings.notifySound]);
  useEffect(
    () =>
      onDone(() => {
        setShown((x) => ({ n: (x?.n ?? 0) + 1, done: true }));
        if (volume.current > 0) void playSound("huntTriumph", volume.current, "notify", "hunter");
      }),
    [],
  );
  const n = shown?.n;
  useEffect(() => {
    if (n === undefined) return;
    const timer = setTimeout(() => setShown(null), TRIUMPH_MS);
    return () => clearTimeout(timer);
  }, [n]);
  if (!shown) return null;
  const text = t(shown.done ? "fx.triumph" : "set.style.hunter");
  return createPortal(
    <div className="dh-triumph" key={shown.n} data-testid="dh-triumph" aria-hidden="true">
      <i />
      <b>{text}</b>
      <b>{text}</b>
    </div>,
    document.body,
  );
}

/** Demon Hunter above content: embers and the candlelight that follows the pointer. */
function HunterOver() {
  const { appearance } = useApp();
  const embers = useMemo(() => hunterEmbers(36), []);
  return (
    <>
      {appearance.candle && (
        <div className="dh-candle gr-mv" data-testid="dh-candle">
          <i />
        </div>
      )}
      {appearance.triumph && !systemReducesMotion() && <Triumph />}
      {appearance.particles && (
        <div className="dh-embers" data-testid="dh-embers">
          {embers.map((e, i) => (
            <i
              key={i}
              className={i % 4 === 3 ? "red" : undefined}
              style={{
                left: e.left,
                width: e.size,
                height: e.size,
                animationDuration: e.dur,
                animationDelay: e.delay,
                ["--dx" as string]: e.dx,
              }}
            />
          ))}
        </div>
      )}
    </>
  );
}

/** Demon Hunter artwork: a single <style>, rewritten only when light or dark changes. */
export function useHunterArt(on: boolean) {
  useEffect(() => {
    if (!on) return;
    const root = document.documentElement;
    const style = document.getElementById("dh-art") ?? document.createElement("style");
    style.id = "dh-art";
    document.head.appendChild(style);
    let last = "";
    const write = () => {
      const mode = root.dataset.mode === "light" ? "light" : "dark";
      if (mode === last) return;
      last = mode;
      style.textContent = hunterArtCss(mode);
    };
    write();
    const mo = new MutationObserver(write);
    mo.observe(root, { attributes: true, attributeFilter: ["data-mode"] });
    return () => mo.disconnect();
  }, [on]);
}

const LAYERS: Partial<Record<StyleId, () => ReactNode>> = {
  cyber: Cyber,
  diesel: Diesel,
  matrix: Matrix,
  glass: Glass,
  cathedral: Cathedral,
  grimoire: Grimoire,
  citadel: Citadel,
  winter: Winter,
  hunter: Hunter,
};
/**
 * Layers above content (decoration only, no clicks): beams, embers and fog in Cathedral, the candlelight in Grimoire,
 * snow in Citadel, embers in Demon Hunter.
 */
const OVER: Partial<Record<StyleId, () => ReactNode>> = {
  cathedral: CathedralOver,
  grimoire: GrimoireOver,
  citadel: CitadelOver,
  hunter: HunterOver,
};

export function ThemeFx() {
  const { appearance } = useApp();
  useActiveWindow();
  const on = THEMED.has(appearance.style) && !appearance.reduceMotion && appearance.effects > 0;
  usePointerLight(on && appearance.style === "glass");
  useGrimoireArt(appearance.style === "grimoire", appearance.accent);
  useCandle(on && (appearance.style === "grimoire" || appearance.style === "hunter") && appearance.candle);
  useSealStamp(on && (appearance.style === "grimoire" || appearance.style === "hunter"));
  useCitadelArt(appearance.style === "citadel", appearance.accent);
  useIdleFrost(on && appearance.style === "citadel" && appearance.frost);
  useIceCrack(on && appearance.style === "citadel");
  useWinterArt(appearance.style === "winter");
  useHunterArt(appearance.style === "hunter");
  const Layer = LAYERS[appearance.style];
  const Over = OVER[appearance.style];
  if (!on || !Layer) return null;
  return (
    <>
      <div className="theme-fx" aria-hidden="true" data-testid="theme-fx" data-theme={appearance.style}>
        <Layer />
      </div>
      {Over && (
        <div
          className="theme-fx theme-fx-over"
          aria-hidden="true"
          data-testid="theme-fx-over"
          data-theme={appearance.style}
        >
          <Over />
        </div>
      )}
    </>
  );
}
