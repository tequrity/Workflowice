// Workflowice demo video with made-up data (e2e/demo.html): the script clicks through the app with captions and a
// visible cursor, frames are captured via the Chromium protocol (screencast), and ffmpeg joins them in ./Workflowice.sh
// demo-video. The app sits in a 1440×900 frame with captions on a separate strip below it, so they never cover the
// bottom panels (input, charts, sliders).
// Usage: node e2e/demo-video.mjs <demo URL> <chrome> <frames dir>. Writes frames, frames/list.txt (durations for ffmpeg
// concat), shots/*.png (check frames) and log.txt (failed steps). Exit code 1 if a step failed.
import { chromium } from "playwright-core";
import { mkdirSync, writeFileSync } from "node:fs";

const [BASE, CHROME, OUT] = process.argv.slice(2);
if (!BASE || !CHROME || !OUT) {
  console.error("node e2e/demo-video.mjs <demo URL> <chrome> <dir>");
  process.exit(2);
}
const W = 1440,
  H = 900,
  BAND = 96;
mkdirSync(`${OUT}/shots`, { recursive: true });

const browser = await chromium.launch({
  executablePath: CHROME,
  args: ["--lang=uk-UA", "--font-render-hinting=none"],
  env: { ...process.env, LANGUAGE: "uk", LANG: "uk_UA.UTF-8", LC_ALL: "uk_UA.UTF-8" },
});
const ctx = await browser.newContext({ viewport: { width: W, height: H + BAND }, locale: "uk-UA" });
const page = await ctx.newPage();
// Wrapper from the same origin as the demo (frame in the same process): the app in a frame, the caption strip below it.
const origin = new URL(BASE).origin;
await page.route(`${origin}/__video`, (r) =>
  r.fulfill({
    contentType: "text/html; charset=utf-8",
    body: `<!doctype html><html><body style="margin:0;background:#0d0f13;overflow:hidden">
<iframe name="app" src="${BASE}?clock=12:20&page=chat" style="display:block;width:${W}px;height:${H}px;border:0"></iframe>
<div id="demo-caption" style="height:${BAND}px;display:flex;align-items:center;justify-content:center;padding:0 48px;box-sizing:border-box;color:#f4f6fa;font:600 24px/1.35 'Noto Sans',system-ui,sans-serif;text-align:center;border-top:1px solid #262a33;opacity:0;transition:opacity .35s"></div>
</body></html>`,
  }),
);
// Frames via the Chromium protocol (screencast): a frame arrives only when the screen changed; duration comes from timestamps.
mkdirSync(`${OUT}/frames`, { recursive: true });
const cdp = await ctx.newCDPSession(page);
const frames = [];
// Splicing: while the page reloads (blank frame, "Loading…") no frames are written, so the video jumps straight to the
// ready page; the frame before a pause ends where the pause starts.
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
  const name = `${OUT}/frames/${String(frames.length).padStart(6, "0")}.jpg`;
  writeFileSync(name, Buffer.from(f.data, "base64"));
  frames.push({ name, t: f.metadata.timestamp });
  await cdp.send("Page.screencastFrameAck", { sessionId: f.sessionId }).catch(() => {});
});
await cdp.send("Page.startScreencast", {
  format: "jpeg",
  quality: 92,
  maxWidth: W,
  maxHeight: H + BAND,
  everyNthFrame: 1,
});
const log = [];
page.on("console", (m) => {
  if (m.type() === "error") log.push(`console: ${m.text().slice(0, 240)}`);
});
page.on("pageerror", (e) => log.push(`pageerror: ${e.message.slice(0, 300)}`));

// Visible cursor and captions: the screencast does not include the system cursor.
await ctx.addInitScript(() => {
  if (window === window.top) return; // cursor only inside the app, not on the caption strip
  addEventListener("DOMContentLoaded", () => {
    const c = document.createElement("div");
    c.id = "demo-cursor";
    c.style.cssText =
      "position:fixed;z-index:99999;left:0;top:0;width:22px;height:22px;margin:-3px 0 0 -3px;pointer-events:none;transition:transform .08s";
    c.innerHTML =
      '<svg viewBox="0 0 24 24" width="22" height="22"><path d="M3 2l7 19 2.5-7.5L20 11z" fill="#fff" stroke="#111" stroke-width="1.6" stroke-linejoin="round"/></svg>';
    document.body.appendChild(c);
    addEventListener(
      "mousemove",
      (e) => {
        c.style.left = e.clientX + "px";
        c.style.top = e.clientY + "px";
      },
      true,
    );
    addEventListener(
      "mousedown",
      () => {
        c.style.transform = "scale(.8)";
      },
      true,
    );
    addEventListener(
      "mouseup",
      () => {
        c.style.transform = "";
      },
      true,
    );
  });
});

const wait = (ms) => page.waitForTimeout(ms);
let mx = W / 2,
  my = H / 2;
await page.goto(`${origin}/__video`);
const app = page.frame({ name: "app" });
await app.waitForLoadState();
async function moveTo(x, y) {
  const steps = Math.max(12, Math.round(Math.hypot(x - mx, y - my) / 22));
  await page.mouse.move(x, y, { steps });
  mx = x;
  my = y;
}
async function caption(text, ms = 2600) {
  await page.evaluate((t) => {
    const c = document.getElementById("demo-caption");
    if (!c) return;
    c.textContent = t;
    c.style.opacity = t ? "1" : "0";
  }, text);
  if (ms) await wait(ms);
}
async function point(loc) {
  const l = loc.first();
  await l.scrollIntoViewIfNeeded({ timeout: 3000 });
  const b = await l.boundingBox();
  if (!b) throw new Error("not visible on screen");
  await moveTo(b.x + b.width / 2, b.y + b.height / 2);
  return l;
}
async function click(loc, pause = 700) {
  const l = await point(loc);
  await wait(180);
  await l.click({ timeout: 3000 });
  await wait(pause);
}
async function type(text, delay = 55) {
  await page.keyboard.type(text, { delay });
}
let shot = 0;
async function snap(name) {
  await page.screenshot({ path: `${OUT}/shots/${String(++shot).padStart(2, "0")}-${name}.png` });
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
    await snap(`FAIL-${name}`);
  }
}
// Wait until the page has actually rendered: the first demo load on a busy machine takes up to several seconds.
async function go(params) {
  cut(true);
  await app.goto(`${BASE}?clock=12:20&${params}`);
  await app.locator(".topbar").first().waitFor({ timeout: 30000 });
  await app.waitForFunction(() => !document.querySelector("main")?.textContent?.includes("Завантаження"), null, {
    timeout: 30000,
  });
  await wait(400);
  cut(false);
  await page.mouse.move(mx + 1, my);
  await page.mouse.move(mx, my); // first frame of the ready page
  await wait(1200);
}

// ── Script ──────────────────────────────────────────────────────────────────────────────────────────────────
// A chat entry becomes a timed task, steps are written as a tree, the report builds itself, agents and notes live in
// the same window, everything is local.
const TASK = "Пряниковий будиночок для вітрини";
await go("page=chat");
await step("problem", async () => {
  await caption("Месенджер, трекер часу, нотатки, термінали, звіт у Word — п'ять вікон на один робочий день", 3600);
  await caption("Workflowice — одне вікно, і звіт пишеться сам", 3000);
});

// 1. Entry = task with a timer, in parallel with others.
await step("entry becomes task", async () => {
  await caption("Пишете, що робите, — як у месенджер. Запис одразу стає пунктом звіту", 0);
  await click(app.locator("textarea.composer-text"), 400);
  await type(TASK);
  await wait(500);
  await page.keyboard.press("Enter");
  await wait(2200);
  await caption("▶ — і пішов таймер задачі: окремий трекер часу не потрібен", 0);
  await click(
    app.locator(".msg-wrap").filter({ hasText: TASK }).last().getByRole("button", { name: "Запустити таймер" }),
    2400,
  );
  await snap("chat-new");
});
await step("parallel tasks", async () => {
  await caption("Кілька задач ідуть паралельно — кожна зі своїм часом; одну можна поставити на паузу", 0);
  await click(
    app.locator(".side-item").filter({ hasText: "Святковий торт" }).getByRole("button", { name: "Пауза" }),
    2200,
  );
  await snap("chat-parallel");
});

// 2. Process as a tree — the main feature.
await step("steps from chat", async () => {
  await caption("Клацніть запис — і пишіть кроки задачі прямо з чату", 0);
  await click(app.locator(".msg-card").filter({ hasText: TASK }).last(), 1200);
  for (const line of ["Спекти стіни й дах", "Звірити розміри з ескізом"]) {
    await type(line, 45);
    await page.keyboard.press("Enter");
    await wait(900);
  }
  await snap("steps");
});
await step("sub-steps", async () => {
  await caption("Клацніть крок — і він стає підпунктом: дерево будь-якої глибини", 0);
  await click(app.locator(".step-bubble").filter({ hasText: "Звірити розміри з ескізом" }).last(), 1200);
  for (const line of ["Дах ширший на 2 см — підрізати", "Узгодити колір глазурі з дизайнеркою"]) {
    await type(line, 45);
    await page.keyboard.press("Enter");
    await wait(900);
  }
  await caption("Кроки й підпункти видно в стрічці й деревом у панелі ліворуч", 0);
  await point(app.locator(".side-sub").first()).catch(() => {});
  await wait(3200);
  await snap("steps-tree");
  await page.keyboard.press("Escape");
  await wait(400);
  await page.keyboard.press("Escape");
  await wait(600);
});

// 3. The report builds itself — with the same tree. Navigate via the section button, not a reload: the demo keeps
// what was just typed only in page memory.
await step("report", async () => {
  await click(app.locator(".nav-item[aria-label='Звіт']"), 1400);
  await caption("Увечері звіт уже готовий: усі записи дня — без жодного переписування", 3000);
  await caption("«Показати деталі» — і в звіті все дерево кроків", 0);
  await click(app.getByText("Показати деталі"), 1500);
  await point(app.getByText("Дах ширший на 2 см").last());
  await wait(3600);
  await snap("report-tree");
  await caption("Одна кнопка — і звіт у буфері, готовий для листа чи месенджера", 0);
  await click(app.getByRole("button", { name: "Копіювати звіт" }), 2400);
});

// 4. Where the day went.
await go("page=stats&statsPeriod=day&clock=18:05");
await step("stats", async () => {
  await caption("Куди пішов день — видно на шкалі: коли йшла кожна задача", 3600);
  await snap("stats-day");
  await caption("За тиждень, місяць чи свій період — без ручних таблиць", 0);
  await click(app.getByRole("button", { name: "Тиждень", exact: true }), 2600);
  await snap("stats-week");
});

// 5. Agents next to the work.
await go("page=flow");
await step("flow", async () => {
  await caption("Термінали й ШІ-агенти — у тому ж вікні, кожен у теці свого проєкту", 0);
  await click(app.getByText("Бот замовлень").first(), 1600);
  await click(app.locator(".flow-channels .flow-channel").first(), 1600);
  await snap("flow");
  await caption("Що агент змінив за сесію і скільки це коштувало", 0);
  await click(app.getByRole("button", { name: "Зміни", exact: true }), 2400);
  await snap("flow-diff");
  await click(app.getByRole("button", { name: "Закрити", exact: true }), 700);
  await click(app.getByRole("button", { name: "Витрати" }), 2400);
  await snap("flow-costs");
});
await go("page=stats&statsView=agents&statsPeriod=day&clock=18:05");
await step("agents separately", async () => {
  await caption("Робота агентів рахується окремо від вашої — у звіт і ваш час вона не змішується", 3400);
  await snap("stats-agents");
});

// 6. Notes, planner, privacy.
await go("page=chat");
await step("notes from chat", async () => {
  await caption("Важливий запис — у нотатки однією кнопкою", 0);
  const card = app.locator(".msg-wrap").filter({ hasText: "Рецепт: хліб на заквасці" }).last();
  await point(card);
  await wait(500);
  await click(card.getByRole("button", { name: "У нотатки" }), 1800);
});
await go("page=notes&note=n3");
await step("notes", async () => {
  await caption("Нотатки — деревом, з посиланнями [[…]] і тегами; можна зберігати звичайними .md, як в Obsidian", 0);
  await click(app.getByText("Чому не підійшло тісто").first(), 1600);
  await click(app.getByText("Рецепт: житній хліб").first(), 2200);
  await snap("notes");
});
await go("page=planner");
await step("planner", async () => {
  await caption("Події з нагадуваннями — у тому ж вікні; виконана подія потрапляє у звіт", 0);
  await click(app.getByText("Дзвінок з фотографом").first(), 2600);
  await snap("planner-event");
  await page.keyboard.press("Escape");
  await wait(500);
});
await go("page=chat&style=glass&theme=dark");
await step("privacy", async () => {
  await caption("Без хмари й облікових записів: усе на вашому комп'ютері й зашифровано паролем", 3400);
  await snap("chat-glass");
});

// 7. Finale.
await go("page=flow&style=cyber&theme=dark&chan=2");
await step("finale", async () => {
  await caption("12 стилів, темна й світла теми", 2200);
  await go("page=report&style=matrix&theme=light");
  await wait(1600);
  await caption("Workflowice — робочий день в одному вікні", 3400);
  await snap("final");
});
await caption("", 600);

await wait(300);
await cdp.send("Page.stopScreencast").catch(() => {});
const end = Date.now() / 1000;
const list = frames
  .map(
    (f, i) =>
      `file '${f.name.split("/").pop()}'\nduration ${Math.max(0.02, (f.endAt ?? frames[i + 1]?.t ?? end) - f.t).toFixed(3)}`,
  )
  .join("\n");
writeFileSync(`${OUT}/frames/list.txt`, list + `\nfile '${frames.at(-1).name.split("/").pop()}'\n`);
await ctx.close();
await browser.close();
writeFileSync(`${OUT}/log.txt`, log.join("\n") + "\n");
console.log(log.length ? log.join("\n") : "no errors");
process.exit(log.some((l) => l.startsWith("step")) ? 1 : 0);
