// Section-switch measurement in a Chromium engine: the same measurement as e2e/wk-nav-switch.py
// (e2e/nav-switch.js), plus a main-thread time breakdown from tracing (script, style, layout, paint, raster).
// Run:
//   node e2e/cdp-nav-switch.mjs [--size 1440x900] [--rounds 3] [--cpu 4] <demo URL> …     — headless Chrome
//   node e2e/cdp-nav-switch.mjs --cdp http://127.0.0.1:9222 [--rounds 3]                  — an already running app
//     (WebView2 with WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9222); measures the open page.
//   node e2e/cdp-nav-switch.mjs --android                                                  — the app's WebView in the
//     emulator (debug build, like e2e/android-smoke.mjs).
// --cpu N — slow the CPU down N times (approximates a weaker machine). Output: one JSON line per URL.
import { readFileSync } from "node:fs";
import { chromium, _android as android } from "playwright-core";

const args = process.argv.slice(2);
let size = [1440, 900],
  rounds = 3,
  cpu = 1,
  cdp = null,
  onAndroid = false,
  css = "",
  gpu = false;
const urls = [];
while (args.length) {
  const a = args.shift();
  if (a === "--size") size = args.shift().split("x").map(Number);
  else if (a === "--rounds") rounds = Number(args.shift());
  else if (a === "--cpu") cpu = Number(args.shift());
  else if (a === "--cdp") cdp = args.shift();
  else if (a === "--android") onAndroid = true;
  else if (a === "--gpu")
    gpu = true; // headless Chrome on the GPU (Vulkan) instead of software (SwiftShader)
  else if (a === "--css")
    css = args.shift(); // for experiments: extra CSS injected before measuring
  else urls.push(a);
}
const BODY = readFileSync(new URL("./nav-switch.js", import.meta.url), "utf8");
const JS = `(async (rounds) => {\n${css ? `{ const st = document.createElement("style"); st.textContent = ${JSON.stringify(css)}; document.head.appendChild(st); }\n` : ""}${BODY}\n})`;
const med = (xs) => {
  const s = [...xs].sort((a, b) => a - b);
  return s.length ? s[s.length >> 1] : -1;
};

const GROUPS = {
  script: [
    "FunctionCall",
    "EvaluateScript",
    "RunMicrotasks",
    "TimerFire",
    "FireAnimationFrame",
    "EventDispatch",
    "v8.compile",
    "v8.compileModule",
  ],
  style: ["UpdateLayoutTree", "RecalculateStyles", "ScheduleStyleRecalculation"],
  layout: ["Layout"],
  paint: ["PrePaint", "Paint", "Layerize", "UpdateLayer", "PaintImage", "Commit"],
  raster: ["RasterTask", "GPUTask"],
  decode: ["Decode Image", "ImageDecodeTask", "Decode LazyPixelRef"],
};

/** Tracing during the measurement: total event time by group within 1 s after each click. */
async function traced(page, fn) {
  const s = await page.context().newCDPSession(page);
  const events = [];
  s.on("Tracing.dataCollected", (e) => events.push(...e.value));
  const done = new Promise((r) => s.once("Tracing.tracingComplete", r));
  await s.send("Tracing.start", {
    categories: "devtools.timeline,blink.user_timing,disabled-by-default-devtools.timeline",
    transferMode: "ReportEvents",
  });
  const res = await fn();
  await s.send("Tracing.end");
  await done;
  const marks = events.filter(
    (e) =>
      e.cat?.includes("blink.user_timing") &&
      e.name?.startsWith("nav:") &&
      (e.ph === "R" || e.ph === "I" || e.ph === "n" || e.ph === "b"),
  );
  const wins = marks.map((m) => [m.ts, m.ts + 1e6]);
  const per = wins.map(() => Object.fromEntries(Object.keys(GROUPS).map((k) => [k, 0])));
  for (const e of events) {
    if (e.ph !== "X" || !e.dur) continue;
    const g = Object.keys(GROUPS).find((k) => GROUPS[k].includes(e.name));
    if (!g) continue;
    const i = wins.findIndex(([a, b]) => e.ts >= a && e.ts < b);
    if (i >= 0) per[i][g] += e.dur / 1000;
  }
  return { res, per };
}

async function measure(page, label) {
  if (cpu > 1) {
    const s = await page.context().newCDPSession(page);
    await s.send("Emulation.setCPUThrottlingRate", { rate: cpu });
  }
  let rows,
    per = null;
  try {
    ({ res: rows, per } = await traced(page, () => page.evaluate(JS + `(${rounds})`)));
  } catch {
    rows = await page.evaluate(JS + `(${rounds})`);
  }
  rows = JSON.parse(rows);
  const warm = rows.filter((x) => x.r > 0).length ? rows.filter((x) => x.r > 0) : rows;
  const idx = rows.map((x, i) => (x.r > 0 ? i : -1)).filter((i) => i >= 0);
  const out = {
    url: label,
    settled: med(warm.map((x) => x.settled)),
    ready: med(warm.map((x) => x.ready)),
    commit: med(warm.map((x) => x.commit)),
    layout: med(warm.map((x) => x.layout)),
    gap: med(warm.map((x) => x.gap)),
    drop: med(warm.map((x) => x.drop)),
    worst: Math.max(...warm.map((x) => x.settled)),
    coldSettled: med(rows.filter((x) => x.r === 0).map((x) => x.settled)),
  };
  if (per && per.length === rows.length) {
    out.ms = Object.fromEntries(Object.keys(GROUPS).map((k) => [k, +med(idx.map((i) => per[i][k])).toFixed(1)]));
    const pages = {};
    idx.forEach((i) => {
      (pages[rows[i].page] ??= []).push({ ...per[i], settled: rows[i].settled });
    });
    out.pages = Object.fromEntries(
      Object.entries(pages).map(([k, v]) => [
        k,
        Object.fromEntries(["settled", ...Object.keys(GROUPS)].map((g) => [g, +med(v.map((x) => x[g])).toFixed(1)])),
      ]),
    );
  }
  console.log(JSON.stringify(out));
}

async function eachUrl(browser, newPage) {
  for (const u of urls) {
    const page = await newPage();
    await page.setViewportSize({ width: size[0], height: size[1] });
    await page.goto(u);
    await page.waitForTimeout(4000);
    await measure(page, u.split("?")[1] ?? u);
    await page.close();
  }
}

if (cdp) {
  // Without URLs the open page (the app) is measured; with URLs each opens in a new tab of the same engine
  // (e.g. Edge in a Windows VM — the WebView2 engine — loading a demo served from the host over an SSH tunnel).
  const browser = await chromium.connectOverCDP(cdp);
  const ctx = browser.contexts()[0];
  if (urls.length) await eachUrl(browser, () => ctx.newPage());
  else await measure(ctx.pages()[0], cdp);
  await browser.close();
} else if (onAndroid) {
  const [device] = await android.devices();
  const wv = await device.webView({ pkg: "org.workflowice.Workflowice" });
  await measure(await wv.page(), "android");
  await device.close();
} else {
  const exe =
    process.env.CHROME ??
    ["/usr/bin/google-chrome", "/usr/bin/chromium"].find((p) => {
      try {
        readFileSync(p);
        return true;
      } catch {
        return false;
      }
    });
  const browser = await chromium.launch({
    executablePath: exe,
    headless: true,
    args: gpu ? ["--enable-gpu", "--use-angle=vulkan", "--enable-features=Vulkan"] : [],
  });
  await eachUrl(browser, () => browser.newPage());
  await browser.close();
}
