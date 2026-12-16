// Section-switch measurement inside the app page — shared by WebKitGTK (wk-nav-switch.py) and Chromium engines:
// WebView2, Android WebView, Chrome (cdp-nav-switch.mjs). Body of an async function with a `rounds` parameter;
// returns a JSON string: per click — commit (until the first DOM change, React render), layout (style and layout
// recalculation right after it), ready (frame showing the new page), settled (two more frames), gap (longest frame
// within 1 s), drop (dropped frames within 1 s).
const raf = () => new Promise((r) => requestAnimationFrame(r));
// An off-screen window has no focus, and without focus theme animations pause (fx.css) — for a real user they run.
document.documentElement.dataset.active = "1";
await new Promise((r) => setTimeout(r, 500));
const frames = [];
let run = true;
(function loop(ts) { frames.push(ts); if (run) requestAnimationFrame(loop); })(performance.now());
// Section bar on desktop or bottom bar on phones (there some sections live under "More"; those are skipped).
const navs = [...document.querySelectorAll("nav.side .nav-item:not(.nav-toggle)")].filter((b) => b.offsetParent !== null);
const main = document.querySelector(".main");
const loading = () => !!main.querySelector(':scope p.muted[style*="22"]');
const out = [];
for (let r = 0; r < rounds; r++) {
  // Start from the second section so the first click actually switches something.
  for (const b of [...navs.slice(1), navs[0]]) {
    const label = b.getAttribute("aria-label");
    await raf(); await raf();
    let commit = null, layout = null, t0 = 0;
    const mo = new MutationObserver(() => {
      if (commit !== null) return;
      commit = performance.now() - t0;
      const a = performance.now(); document.body.getBoundingClientRect(); void main.offsetHeight; layout = performance.now() - a;
    });
    mo.observe(main, { childList: true, subtree: true });
    performance.mark(`nav:${r}:${label}`);
    t0 = performance.now();
    b.click();
    let ready = null;
    for (let i = 0; i < 600; i++) {
      const ts = await raf();
      if (b.getAttribute("aria-current") === "page" && !loading()) { ready = ts - t0; break; }
    }
    await raf();
    const settled = (await raf()) - t0;
    mo.disconnect();
    while (performance.now() - t0 < 1000) await raf();
    const fs = frames.filter((x) => x >= t0 - 1 && x <= t0 + 1000);
    let gap = 0, drop = 0;
    for (let i = 1; i < fs.length; i++) { const g = fs[i] - fs[i - 1]; gap = Math.max(gap, g); drop += Math.max(0, Math.round(g / 16.67) - 1); }
    out.push({ r, page: label, t0, commit: +(commit ?? -1).toFixed(1), layout: +(layout ?? -1).toFixed(1), ready: +(ready ?? -1).toFixed(1), settled: +settled.toFixed(1), gap: +gap.toFixed(1), drop });
  }
}
run = false;
return JSON.stringify(out);
