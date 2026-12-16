// Shared by the promo videos (e2e/video/promo.mjs, e2e/video/reel.mjs): browser, a "stage" wrapper with the app in a
// frame and a separate caption strip, frames via the Chromium protocol (screencast), visible cursor, UI translations.
// The app is the real UI on demo data (e2e/demo.html?rec=1, no core); captions never overlap the app
// window: they sit on their own strip outside it.
import { chromium } from "playwright-core";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "../..");

/** UI strings in language lang — from src/i18n/<lang>.ts (so the script clicks the same labels the user sees). */
export function dict(lang) {
  const src = readFileSync(join(ROOT, `src/i18n/${lang}.ts`), "utf8");
  const out = {};
  // Prettier puts strings that contain double quotes into single quotes.
  for (const m of src.matchAll(/^\s*"([^"]+)":\s*(?:"((?:[^"\\]|\\.)*)"|'((?:[^'\\]|\\.)*)'),?\s*$/gm)) {
    const json = m[2] ?? m[3].replace(/\\'|"/g, (c) => (c === '"' ? '\\"' : "'"));
    out[m[1]] = JSON.parse(`"${json}"`);
  }
  return out;
}

/**
 * Start recording. geometry: { vw, vh, dsf } — page size in CSS pixels and density (frame = vw·dsf × vh·dsf);
 * wrapper — wrapper HTML (iframe with name="app", optionally name="phone"/"rem", #demo-caption).
 */
export async function startRecorder({ base, chrome, out, vw, vh, dsf, lang, wrapper, baseParams, pace = 1 }) {
  mkdirSync(`${out}/frames`, { recursive: true });
  mkdirSync(`${out}/shots`, { recursive: true });
  const locale = lang === "uk" ? "uk-UA" : "en-US";
  const browser = await chromium.launch({
    executablePath: chrome,
    args: [`--lang=${locale}`, "--font-render-hinting=none", "--autoplay-policy=no-user-gesture-required"],
    env: {
      ...process.env,
      LANGUAGE: lang,
      LANG: `${locale.replace("-", "_")}.UTF-8`,
      LC_ALL: `${locale.replace("-", "_")}.UTF-8`,
    },
  });
  const ctx = await browser.newContext({ viewport: { width: vw, height: vh }, deviceScaleFactor: dsf, locale });
  const page = await ctx.newPage();
  const origin = new URL(base).origin;
  await page.route(`${origin}/__video`, (r) => r.fulfill({ contentType: "text/html; charset=utf-8", body: wrapper }));

  // With an emulated pixel ratio Chrome reports the canvas size in device pixels without that ratio, and a terminal shown
  // again is drawn enlarged and cut off. Without this property xterm computes the size from the ratio itself.
  await ctx.addInitScript(() => {
    delete ResizeObserverEntry.prototype.devicePixelContentBoxSize;
  });

  // Cursor in each app frame: an arrow on desktop, a "touch" circle on phone; hidden outside the frame.
  await ctx.addInitScript(() => {
    if (window === window.top || window.name === "rem") return;
    addEventListener("DOMContentLoaded", () => {
      const touch = window.name === "phone";
      const c = document.createElement("div");
      let gone = 0;
      c.id = "demo-cursor";
      c.style.cssText = touch
        ? "position:fixed;z-index:99999;left:-99px;top:-99px;width:34px;height:34px;margin:-17px 0 0 -17px;border-radius:50%;background:rgba(120,130,150,.35);border:2px solid rgba(255,255,255,.85);box-shadow:0 0 0 1px rgba(0,0,0,.25);pointer-events:none;opacity:0;transition:transform .12s,background .12s,opacity .2s"
        : "position:fixed;z-index:99999;left:-99px;top:-99px;width:22px;height:22px;margin:-3px 0 0 -3px;pointer-events:none;transition:transform .08s";
      if (!touch)
        c.innerHTML =
          '<svg viewBox="0 0 24 24" width="22" height="22"><path d="M3 2l7 19 2.5-7.5L20 11z" fill="#fff" stroke="#111" stroke-width="1.6" stroke-linejoin="round"/></svg>';
      document.body.appendChild(c);
      addEventListener(
        "mousemove",
        (e) => {
          c.style.left = e.clientX + "px";
          c.style.top = e.clientY + "px";
          c.style.display = "";
        },
        true,
      );
      document.documentElement.addEventListener("mouseleave", () => {
        c.style.display = "none";
      });
      addEventListener(
        "mousedown",
        () => {
          c.style.transform = "scale(.8)";
          // A finger is on the screen only during the tap: the circle must not stay lying over the text.
          if (touch) {
            clearTimeout(gone);
            c.style.opacity = "1";
            c.style.background = "rgba(120,130,150,.6)";
          }
        },
        true,
      );
      addEventListener(
        "mouseup",
        () => {
          c.style.transform = "";
          if (touch) {
            c.style.background = "rgba(120,130,150,.35)";
            gone = setTimeout(() => (c.style.opacity = "0"), 350);
          }
        },
        true,
      );
    });
  });

  // Frames arrive only when the screen changed; duration comes from timestamps. While a frame reloads, no frames are
  // written (splice): the video jumps straight to the ready page.
  const cdp = await ctx.newCDPSession(page);
  const frames = [];
  let hold = false;
  const cut = (on) => {
    hold = on;
    if (on && frames.length) frames.at(-1).endAt ??= Date.now() / 1000;
  };
  cdp.on("Page.screencastFrame", async (f) => {
    if (hold) {
      await cdp.send("Page.screencastFrameAck", { sessionId: f.sessionId }).catch(() => {});
      return;
    }
    const name = `${out}/frames/${String(frames.length).padStart(6, "0")}.jpg`;
    writeFileSync(name, Buffer.from(f.data, "base64"));
    frames.push({ name, t: f.metadata.timestamp });
    await cdp.send("Page.screencastFrameAck", { sessionId: f.sessionId }).catch(() => {});
  });
  const log = [];
  page.on("pageerror", (e) => log.push(`pageerror: ${e.message.slice(0, 300)}`));
  page.on("console", (m) => {
    if (m.type() === "error" && !/favicon|ResizeObserver/.test(m.text()))
      log.push(`console: ${m.text().slice(0, 240)}`);
  });

  await page.goto(`${origin}/__video`);
  await cdp.send("Page.startScreencast", {
    format: "jpeg",
    quality: 90,
    maxWidth: Math.round(vw * dsf),
    maxHeight: Math.round(vh * dsf),
    everyNthFrame: 1,
  });

  // pace > 1 — longer pauses between actions (a calmer video); typing speed is unchanged.
  const wait = (ms) => page.waitForTimeout(Math.round(ms * pace));
  let mx = vw / 2,
    my = vh / 2;
  const frame = (name) => page.frame({ name });

  async function moveTo(x, y, speed = 22) {
    const steps = Math.max(10, Math.round(Math.hypot(x - mx, y - my) / speed));
    await page.mouse.move(x, y, { steps });
    mx = x;
    my = y;
  }
  /** Caption on the strip below the app; ms — how long to show it (0 — don't wait). */
  async function caption(text, ms = 2600) {
    await page.evaluate((t) => {
      const c = document.getElementById("demo-caption");
      if (!c) return;
      c.style.opacity = "0";
      setTimeout(
        () => {
          c.innerHTML = t ? `<div>${t}</div>` : "";
          c.style.opacity = t ? "1" : "0";
        },
        t && c.textContent ? 220 : 0,
      );
    }, text);
    if (ms) await wait(ms);
  }
  async function point(loc, opts = {}) {
    const l = loc.first();
    if (opts.scroll !== false) await l.scrollIntoViewIfNeeded({ timeout: 4000 });
    const b = await l.boundingBox();
    if (!b) throw new Error("not visible on screen");
    await moveTo(b.x + b.width * (opts.fx ?? 0.5), b.y + b.height * (opts.fy ?? 0.5));
    return l;
  }
  /** Click visibly: the cursor moves to the element, then the mouse clicks at that same point. */
  async function click(loc, pause = 700, opts = {}) {
    await point(loc, opts);
    await wait(160);
    await page.mouse.down();
    await wait(70);
    await page.mouse.up();
    await wait(pause);
  }
  async function type(text, delay = 55) {
    await page.keyboard.type(text, { delay });
  }
  let shot = 0;
  async function snap(name) {
    await page.screenshot({ path: `${out}/shots/${String(++shot).padStart(2, "0")}-${name}.png` });
  }
  async function step(name, fn) {
    try {
      await fn();
    } catch (e) {
      log.push(
        `step "${name}": ${String(e.message ?? e)
          .split("\n")[0]
          .slice(0, 240)}`,
      );
      await snap(`FAIL-${name.replace(/[^\p{L}\p{N}]+/gu, "-")}`).catch(() => {});
      // An open dialog must not break the following steps.
      for (let i = 0; i < 2; i++) await page.keyboard.press("Escape").catch(() => {});
    }
  }
  /**
   * Reload the frame with demo parameters (spliced — no loading frames) and wait for the ready page. The old caption
   * disappears together with the old page; cap — the caption of the new one, null — keep the current one.
   * stay — leave the splice open, to prepare the scene off camera; the caller ends it with cut(false).
   */
  async function go(params, name = "app", ready = ".topbar", cap = "", stay = false) {
    cut(true);
    if (cap !== null) await caption(cap, 0);
    const f = frame(name);
    await f.goto(`${base}?${baseParams}${name === "phone" ? "&seq=5000&ua=android" : ""}&${params}`);
    await f.locator(ready).first().waitFor({ timeout: 30000 });
    await f
      .waitForFunction((l) => !document.querySelector("main")?.textContent?.includes(l), DICT["common.loading"], {
        timeout: 30000,
      })
      .catch(() => {});
    await f.evaluate(() => document.fonts.ready);
    await wait(900);
    if (stay) return;
    cut(false);
    await page.mouse.move(mx + 1, my);
    await page.mouse.move(mx, my);
    await wait(500);
  }
  /** Splice through the frame's sections and return to the first: lazy pages get loaded, so no "Loading…" appears on camera. */
  async function warm(name, navs) {
    cut(true);
    const f = frame(name);
    for (const n of [...navs, navs[0]]) {
      await f
        .locator(`.nav-item[title="${T(n)}"]`)
        .first()
        .click({ timeout: 5000 })
        .catch(() => {});
      await f
        .waitForFunction((l) => !document.querySelector("main")?.textContent?.includes(l), DICT["common.loading"], {
          timeout: 15000,
        })
        .catch(() => {});
      await wait(500);
    }
    await wait(400);
    cut(false);
  }
  const DICT = dict(lang);
  const T = (k, vars = {}) => (DICT[k] ?? k).replace(/\{(\w+)\}/g, (_, v) => vars[v] ?? `{${v}}`);

  async function finish() {
    await wait(300);
    await cdp.send("Page.stopScreencast").catch(() => {});
    const end = Date.now() / 1000;
    const list = frames
      .map(
        (f, i) =>
          `file '${f.name.split("/").pop()}'\nduration ${Math.max(0.02, (f.endAt ?? frames[i + 1]?.t ?? end) - f.t).toFixed(3)}`,
      )
      .join("\n");
    writeFileSync(`${out}/frames/list.txt`, list + `\nfile '${frames.at(-1).name.split("/").pop()}'\n`);
    await ctx.close();
    await browser.close();
    writeFileSync(`${out}/log.txt`, log.join("\n") + "\n");
    console.log(log.length ? log.join("\n") : "no errors");
    return log.some((l) => l.startsWith("step")) ? 1 : 0;
  }

  return {
    page,
    frame,
    wait,
    moveTo,
    caption,
    point,
    click,
    type,
    snap,
    step,
    go,
    warm,
    T,
    cut,
    finish,
    log,
    mouse: () => ({ x: mx, y: my }),
  };
}
