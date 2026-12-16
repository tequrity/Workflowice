// Instagram Reel in English (~1 min, 1080×1920, 30 fps, silent): mostly the app's phone layout at full width,
// the desktop clips start with the whole window and then zoom in on the part the caption is about. Page is 540×960 CSS
// pixels at density 2.
// Instagram safe zones: the top ~250 and bottom ~350 px of the frame (125 and 175 CSS) stay empty; captions in a large
// font on a separate strip ABOVE the app, not over it. UI and data in English (?lang=en, e2e/demo-en.ts).
// Usage: node e2e/video/reel.mjs <demo URL> <chrome> <dir>.
import { startRecorder } from "./recorder.mjs";

const [BASE, CHROME, OUT] = process.argv.slice(2);
if (!BASE || !CHROME || !OUT) {
  console.error("node e2e/video/reel.mjs <demo URL> <chrome> <dir>");
  process.exit(2);
}
const VW = 540,
  VH = 960,
  TOP = 128,
  CAP = 124,
  ST = TOP + CAP + 8,
  SH = 784 - ST,
  SIDE = 30,
  BW = VW - 2 * SIDE,
  DW = 1100,
  DH = 760,
  K = BW / DW;

const wrapper = `<!doctype html><html><head><meta charset="utf-8"><style>
html,body{margin:0;width:${VW}px;height:${VH}px;overflow:hidden;font-family:'Noto Sans',system-ui,sans-serif;
  background:radial-gradient(700px 500px at 50% 30%,#1c2242 0%,#0b0d12 75%)}
#demo-caption{position:absolute;left:0;right:0;top:${TOP}px;height:${CAP}px;display:flex;align-items:center;justify-content:center;padding:0 26px;
  box-sizing:border-box;color:#fff;font:800 29px/1.22 'Noto Sans',system-ui,sans-serif;text-align:center;letter-spacing:-.2px;opacity:0;transition:opacity .25s}
#demo-caption em{font-style:normal;color:#8fb0ff}
#stage{position:absolute;left:0;top:${ST}px;width:${VW}px;height:${SH}px;overflow:hidden}
#phone{position:absolute;left:${SIDE}px;top:0;width:${VW - 2 * SIDE}px;height:${SH}px;border:0;border-radius:22px;background:#fff;
  box-shadow:0 0 0 2px #2a2e37,0 16px 40px rgba(0,0,0,.5)}
#deskbox{position:absolute;left:${SIDE}px;top:0;width:${BW}px;height:${SH}px;border-radius:22px;overflow:clip;background:#0f1218;
  box-shadow:0 0 0 2px #2a2e37,0 16px 40px rgba(0,0,0,.5);opacity:0}
#app{width:${DW}px;height:${DH}px;border:0;transform-origin:0 0;transition:transform .8s cubic-bezier(.4,0,.2,1)}
#card{position:absolute;inset:0;display:flex;opacity:0;align-items:center;justify-content:center;flex-direction:column;gap:16px;color:#f4f6fa;text-align:center}
#card img{width:110px;height:auto}
#card .big{font:800 48px/1.1 'Noto Sans',system-ui,sans-serif;letter-spacing:-.5px}
#card .sub{font:600 26px/1.3 'Noto Sans',system-ui,sans-serif;color:#d6ddf0;padding:0 30px}
#card .small{font:500 21px/1.3 'Noto Sans',system-ui,sans-serif;color:#9fb0d0}
</style></head><body>
<div id="demo-caption"></div>
<div id="stage">
  <iframe name="phone" id="phone" src="about:blank"></iframe>
  <div id="deskbox"><iframe name="app" id="app" src="about:blank"></iframe></div>
  <div id="card"></div>
</div>
</body></html>`;

const R = await startRecorder({
  base: BASE,
  chrome: CHROME,
  out: OUT,
  vw: VW,
  vh: VH,
  dsf: 2,
  lang: "en",
  wrapper,
  baseParams: "rec=1&clock=12:20&lang=en",
});
const { page, frame, cut, wait, caption, click, type, snap, step, go, warm, T } = R;
const app = frame("app");
const phone = frame("phone");
/** What is shown: "phone" — phone filling the frame, "desk" — scaled-down desktop, "card" — a card. Hidden only via opacity:
 *  Chrome does not paint frames in a display:none iframe, and the page inside does not finish loading. */
const show = (what) =>
  page.evaluate((w) => {
    for (const [id, on] of [
      ["phone", w === "phone"],
      ["deskbox", w === "desk"],
      ["card", w === "card"],
    ]) {
      const el = document.getElementById(id);
      el.style.opacity = on ? "1" : "0";
      el.style.zIndex = on ? "2" : "1";
    }
  }, what);
const card = (html) =>
  page.evaluate((h) => {
    document.getElementById("card").innerHTML = h;
  }, html);
const label = (loc, key) => loc.locator(`[aria-label="${T(key)}"]`);
const demo = (f, fn, ...args) =>
  f.evaluate(([src, a]) => new Function("d", "a", `return (${src})(d, ...a)`)(window.__demo, a), [fn.toString(), args]);
/** Zoom of the desktop: null — the whole window, otherwise the region of the app page that fills the frame. */
const zoom = (region, animate = true) =>
  page.evaluate(
    ([g, on, bw, sh, k, dh]) => {
      const el = document.getElementById("app");
      el.style.transition = on ? "" : "none";
      const z = g ? bw / g.w : k;
      const y = g ? -Math.max(0, g.y) * z : (sh - dh * k) / 2;
      el.style.transform = `translate(${g ? -g.x * z : 0}px, ${y}px) scale(${z})`;
      void el.offsetWidth;
    },
    [region, animate, BW, SH, K, DH],
  );
/** Region of the app page around an element: w wide, anchored at the element's corner (x, y — shift). */
const around = (selector, w, { x = -10, y = -10 } = {}) =>
  app.evaluate(
    ([sel, width, dx, dy]) => {
      const q = document.querySelector(sel).getBoundingClientRect();
      return { x: Math.max(0, q.left + dx), y: q.top + dy, w: width };
    },
    [selector, w, x, y],
  );
/** The bottom of the chat on the desktop: the left side, where the text is typed, or the right one with the entries. */
const chatBottom = (side, w) =>
  app.evaluate(
    ([right, width, ratio]) => {
      const q = document.querySelector(".chat-main").getBoundingClientRect();
      return { x: right ? q.right - width + 10 : q.left - 10, y: q.bottom + 14 - width * ratio, w: width };
    },
    [side === "right", w, SH / BW],
  );
const chatWidth = () => app.evaluate(() => document.querySelector(".chat-main").getBoundingClientRect().width + 20);
/** Click in the scaled-down desktop — no visible cursor (the frame is scaled), just click the element. */
const tap = (loc) => loc.first().evaluate((el) => el.click());

// 0–4 s: hook — one app, many faces.
await step("hook", async () => {
  await show("phone");
  for (const [i, p] of [
    "style=grimoire&theme=dark&page=planner",
    "style=glass&theme=dark&page=notes&side=0",
    "style=winter&theme=light&mood=frost&page=chat&side=0",
    "style=cyber&theme=dark&page=report",
  ].entries()) {
    await go(p, "phone", ".topbar", i ? null : "Your whole workday<br>in <em>one window</em>");
    await wait(450);
  }
});

// Chat → task with a timer → steps.
const TASK = "Bake the gingerbread house";
await go(
  "page=chat&style=a&theme=light&side=0",
  "phone",
  ".topbar",
  "Type what you're doing —<br>like texting a friend",
  true,
);
await warm("phone", ["nav.chat", "nav.report"]);
await step("chat", async () => {
  await click(phone.locator("textarea.composer-text"), 200);
  await type(TASK, 50);
  await page.keyboard.press("Enter");
  await wait(1200);
  await caption("Tap ▶ — every entry<br>becomes a <em>timed task</em>", 0);
  await click(label(phone.locator(".msg-wrap").filter({ hasText: TASK }).last(), "chat.startTimer"), 2300);
  await snap("chat-timer");
});
await step("steps", async () => {
  await caption("Add steps — they grow<br>into a tree", 0);
  await click(phone.locator(".msg-wrap").filter({ hasText: TASK }).last().locator(".msg-card"), 600);
  for (const s of ["Walls and the roof", "Icing as in the sketch"]) {
    await type(s, 40);
    await page.keyboard.press("Enter");
    await wait(600);
  }
  await wait(900);
  await page.keyboard.press("Escape");
  await wait(200);
});
await step("report", async () => {
  await caption("Your daily report<br><em>writes itself</em>", 0);
  await click(phone.locator(`.nav-item[title="${T("nav.report")}"]`), 1100);
  const box = phone.locator(".page").first();
  await box.evaluate((el) => el.scrollTo({ top: el.scrollHeight, behavior: "smooth" }));
  await wait(1700);
  await snap("report");
  await caption("One tap — copy it<br>to email or chat", 0);
  await click(phone.locator(`button[aria-label="${T("rep.copy")}"]`), 1700);
});

// Desktop: agents in terminals.
const OUT_EN =
  "\x1b[38;5;114m●\x1b[0m Reading src/pages/Orders.tsx…\r\n\x1b[38;5;114m●\x1b[0m \x1b[1mUpdate\x1b[0m(src/pages/Orders.tsx)\r\n  ⎿  Added 18 lines\r\n" +
  "\x1b[38;5;114m●\x1b[0m \x1b[1mBash\x1b[0m(npm test)\r\n  ⎿  \x1b[32m✓ 86 tests passed\x1b[0m\r\n\r\nDone: every past order\r\nnow has the button.\r\n";
await step("agents", async () => {
  await go("page=flow&chan=4&theme=dark&style=cyber", "app", ".topbar, .flow-head", null, true);
  await demo(
    app,
    (d, s) => d.screen(1, s),
    "\x1b[1;38;5;173m✻ Claude Code\x1b[0m\r\n\x1b[2m  ~/Projects/Bakery website\x1b[0m\r\n\r\n> Add an “Order again”\r\n  button to the website\r\n\r\n",
  );
  // The terminal fills in a moment after the channel is opened: the scene starts with the request already on screen.
  await tap(app.locator(".flow-channels .flow-channel"));
  await caption("On your PC: AI agents<br>in <em>real terminals</em>", 0);
  await zoom(null, false);
  await show("desk");
  await wait(1200);
  cut(false);
  await page.mouse.move(5, 5);
  await wait(900);
  await zoom(await around(".flow-term", 430));
  await wait(700);
  await demo(app, (d, s) => d.agentType(1, s, 110), OUT_EN);
  await wait(1100);
  await snap("flow");
});
await step("waiting", async () => {
  await caption("One channel per project.<br>See who's <em>waiting for you</em>", 0);
  await zoom(await around(".flow-channels", 340));
  await wait(900);
  await demo(app, (d) => d.waiting(2, true));
  await wait(1700);
  await snap("flow-channels");
});

// Desktop ↔ phone.
await step("sync", async () => {
  await go("page=chat&style=a&theme=dark&side=0", "phone", ".topbar", null);
  await go("page=chat&style=a&theme=dark&side=0", "app", ".topbar", "Write on your PC…", true);
  // The whole width of the chat: the entries of the day are in view while the new one is being typed.
  await zoom(await chatBottom("left", await chatWidth()), false);
  await show("desk");
  await app.locator("textarea.composer-text").focus();
  await wait(500);
  cut(false);
  await type("Count the gingerbread", 35);
  await page.keyboard.press("Enter");
  await zoom(await chatBottom("right", 520));
  await wait(1300);
  const mine = (f) => f.locator(".msg-wrap").filter({ hasText: "Count the gingerbread" }).last();
  await tap(label(mine(app), "chat.startTimer"));
  await wait(1800);
  await snap("sync-pc");
  await phone
    .locator(".chat-main .page")
    .evaluate((el) => el.scrollTo({ top: el.scrollHeight }))
    .catch(() => {});
  await caption("…it's already on your phone.<br><em>Stop the timer</em> from anywhere", 0);
  await show("phone");
  await wait(2000);
  await click(label(mine(phone), "tasks.pause"), 1500);
  await snap("sync");
  await caption("End-to-end encrypted.<br>Your server — or just your PC", 2300);
});

// Themes.
await step("themes", async () => {
  for (const [i, p] of [
    "style=cathedral&theme=dark&page=chat&side=0",
    "style=glass&theme=light&page=planner",
    "style=cyber&theme=dark&page=stats&statsPeriod=day&clock=18:05",
    "style=citadel&theme=light&page=chat&side=0",
    "style=winter&theme=dark&mood=dusk&page=planner",
    "style=heraldic&theme=light&page=report",
    "style=diesel&theme=dark&page=chat&side=0",
    "style=grimoire&theme=light&page=report",
  ].entries()) {
    await go(p, "phone", ".topbar", i ? null : "<em>12 styles</em><br>dark &amp; light");
    await wait(600);
  }
  await snap("themes");
});

await step("finale", async () => {
  await card(
    `<img src="/docs/img/logo.png" alt=""><div class="big">Workflowice</div><div class="sub">Your workday in one window</div><div class="small">Linux · Windows · Android</div>`,
  );
  await show("card");
  await caption("Chat → timer → report.<br><em>Done.</em>", 3200);
  await snap("final");
});
process.exit(await R.finish());
