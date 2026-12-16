// Promo video in Ukrainian (~7–8 min, 1920×1080) in eight acts. The app is the real UI on the demo's made-up data
// (e2e/demo.ts, ?rec=1), frame 1536×784 CSS pixels at density 1.25 (a true 1920 px wide, not a stretched 1280),
// captions on an 80 px strip below the app.
// Usage: node e2e/video/promo.mjs <demo URL> <chrome> <dir>; ONLY=3,4 records only these acts (for debugging the
// script).
import { startRecorder } from "./recorder.mjs";

const [BASE, CHROME, OUT] = process.argv.slice(2);
if (!BASE || !CHROME || !OUT) {
  console.error("node e2e/video/promo.mjs <demo URL> <chrome> <dir>");
  process.exit(2);
}
const VW = 1536,
  VH = 864,
  BAND = 80,
  SH = VH - BAND,
  DUO = 1080;
const ONLY = process.env.ONLY ? new Set(process.env.ONLY.split(",").map(Number)) : null;

const wrapper = `<!doctype html><html><head><meta charset="utf-8"><style>
html,body{margin:0;background:#0b0d12;overflow:hidden;width:${VW}px;height:${VH}px;font-family:'Noto Sans',system-ui,sans-serif}
#stage{position:relative;width:${VW}px;height:${SH}px;overflow:hidden;background:#0b0d12}
#app{position:absolute;left:0;top:0;width:${VW}px;height:${SH}px;border:0;transition:width .5s ease}
#phone{position:absolute;left:${DUO + 24}px;top:12px;width:390px;height:${SH - 48}px;padding:12px;border-radius:46px;background:#15171c;
  box-shadow:0 0 0 2px #2a2e37,0 18px 50px rgba(0,0,0,.55);display:none}
#phone iframe{width:390px;height:100%;border:0;border-radius:34px;background:#fff;display:block}
#rem{position:absolute;right:28px;bottom:28px;width:360px;height:168px;border:0;border-radius:14px;box-shadow:0 14px 40px rgba(0,0,0,.45);
  display:none;transform:translateY(30px);opacity:0;transition:transform .45s ease,opacity .45s ease}
#rem.on{transform:none;opacity:1}
#card{position:absolute;inset:0;display:none;align-items:center;justify-content:center;flex-direction:column;gap:22px;color:#f4f6fa;
  background:radial-gradient(1200px 600px at 50% 40%,#1d2340 0%,#0b0d12 70%);text-align:center}
#card .big{font:800 76px/1.1 'Noto Sans',system-ui,sans-serif;letter-spacing:-1px}
#card .sub{font:500 32px/1.35 'Noto Sans',system-ui,sans-serif;color:#c9d1e4;max-width:1200px}
#card img{width:120px;height:auto}
.win{position:absolute;width:300px;height:190px;border-radius:14px;background:#1b1f2a;box-shadow:0 20px 50px rgba(0,0,0,.5);border:1px solid #2f3546;
  color:#e8ecf5;font:600 26px/1.2 'Noto Sans',system-ui,sans-serif;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:12px;
  opacity:0;transform:scale(.85);transition:opacity .35s,transform .35s}
.win.on{opacity:1;transform:none}
.win .bar{position:absolute;top:0;left:0;right:0;height:26px;border-radius:14px 14px 0 0;background:#262b38}
.win .ico{font-size:52px;line-height:1}
#demo-caption{height:${BAND}px;display:flex;align-items:center;justify-content:center;padding:0 60px;box-sizing:border-box;color:#f4f6fa;
  font:600 27px/1.3 'Noto Sans',system-ui,sans-serif;text-align:center;border-top:1px solid #262a33;opacity:0;transition:opacity .3s}
</style></head><body>
<div id="stage">
  <iframe name="app" id="app" src="about:blank"></iframe>
  <div id="phone"><iframe name="phone" src="about:blank"></iframe></div>
  <iframe name="rem" id="rem" src="about:blank"></iframe>
  <div id="card"></div>
</div>
<div id="demo-caption"></div>
</body></html>`;

const R = await startRecorder({
  base: BASE,
  chrome: CHROME,
  out: OUT,
  vw: VW,
  vh: VH,
  dsf: 1.25,
  lang: "uk",
  wrapper,
  baseParams: "rec=1&clock=12:20",
  pace: 1.12,
});
const { page, frame, cut, wait, moveTo, caption, point, click, type, snap, step, go, warm, T } = R;
const app = frame("app");
const phone = frame("phone");
const act = (n) => !ONLY || ONLY.has(n);

/** Full-stage card (intro and finale): html — content; null — hide. */
const card = (html) =>
  page.evaluate((h) => {
    const c = document.getElementById("card");
    c.style.display = h === null ? "none" : "flex";
    if (h !== null) c.innerHTML = h;
  }, html);
/** Stage layout: "desk" is desktop only, "duo" is desktop left, phone right. */
const layout = (mode) =>
  page.evaluate(
    ([m, duo, vw]) => {
      document.getElementById("app").style.width = (m === "duo" ? duo : vw) + "px";
      document.getElementById("phone").style.display = m === "duo" ? "block" : "none";
    },
    [mode, DUO, VW],
  );
/** Switch the section; cap — the next caption, replaced at the click so that it never describes the previous page. */
const nav = async (key, cap) => {
  const item = app.locator(`.nav-item[title="${T(key)}"]`);
  await point(item);
  if (cap) await caption(cap, 0);
  await click(item, 900);
};
/** The cursor goes over what the caption is about, instead of a still picture. */
const look = async (loc, n = 3, ms = 650) => {
  const total = Math.min(n, await loc.count());
  for (let i = 0; i < total; i++) {
    const b = await loc.nth(i).boundingBox();
    if (!b) continue;
    await moveTo(b.x + Math.min(b.width * 0.5, 260), b.y + Math.min(b.height / 2, 20), 12);
    await wait(ms);
  }
};
const label = (loc, key) => loc.locator(`[aria-label="${T(key)}"]`);
const demo = (f, fn, ...args) =>
  f.evaluate(([src, a]) => new Function("d", "a", `return (${src})(d, ...a)`)(window.__demo, a), [fn.toString(), args]);

// ── 1. Intro: six windows → one ──────────────────────────────────────────────────────────────────────────────────
if (act(1))
  await step("intro", async () => {
    const wins = [
      ["💬", "Месенджер", 160, 70],
      ["⏱️", "Таймер", 560, 150],
      ["📅", "Календар", 980, 60],
      ["📝", "Нотатки", 240, 400],
      ["📄", "Звіт у Word", 650, 440],
      [">_", "Термінали", 1060, 360],
    ];
    await card(
      wins
        .map(
          ([i, n, x, y]) =>
            `<div class="win" style="left:${x}px;top:${y}px"><div class="bar"></div><div class="ico">${i}</div>${n}</div>`,
        )
        .join(""),
    );
    await caption("Месенджер, таймер, календар, нотатки, звіт у Word, термінали — шість вікон на один день", 0);
    for (let i = 0; i < wins.length; i++) {
      await page.evaluate((k) => document.querySelectorAll("#card .win")[k].classList.add("on"), i);
      await wait(650);
    }
    await wait(2600);
    await caption("А якщо все це — одне вікно?", 0);
    await card(null);
    for (const p of [
      "page=flow&style=cyber&theme=dark&chan=2",
      "page=notes&note=n8&style=glass&theme=dark",
      "page=report&details=1&style=heraldic&theme=dark",
      "page=planner&style=winter&theme=light&mood=frost",
    ]) {
      await go(p, "app", ".topbar", null);
      await wait(1500);
    }
    await card(
      `<img src="/docs/img/logo.png" alt=""><div class="big">Workflowice</div><div class="sub">Робочий день в одному вікні — на ПК і в телефоні</div>`,
    );
    await caption("Знайомтесь — Workflowice", 2900);
    await snap("intro");
    await card(null);
  });

// ── 2. Daily work ─────────────────────────────────────────────────────────────────────────────────────────────
const TASK = "Пряниковий будиночок для вітрини";
if (act(2)) {
  await go("page=chat");
  await step("entry", async () => {
    await caption("Пишете, що робите, — як у месенджер. Кожен запис одразу йде у звіт", 0);
    await click(app.locator("textarea.composer-text"), 400);
    await type(TASK);
    await wait(500);
    await page.keyboard.press("Enter");
    await wait(2600);
  });
  const mine = () => app.locator(".msg-wrap").filter({ hasText: TASK }).last();
  await step("timer", async () => {
    await caption("▶ — і пішов таймер задачі. Окремий трекер часу не потрібен", 0);
    await click(label(mine(), "chat.startTimer"), 1300);
    await look(mine().locator(".msg-card"), 1, 1200);
    await snap("chat-timer");
  });
  await step("parallel", async () => {
    await caption("Кілька задач ідуть паралельно, кожна зі своїм часом; зайву — на паузу", 0);
    await click(
      app
        .locator(".side-item")
        .filter({ hasText: "Святковий торт" })
        .locator(`[aria-label="${T("tasks.pause")}"]`),
      1200,
    );
  });
  await step("steps", async () => {
    await caption("Клацніть запис — і пишіть кроки задачі прямо з чату", 0);
    await click(mine().locator(".msg-card"), 1200);
    for (const line of ["Спекти стіни й дах", "Звірити розміри з ескізом"]) {
      await type(line, 45);
      await page.keyboard.press("Enter");
      await wait(1000);
    }
    await wait(1200);
  });
  await step("sub-steps", async () => {
    await caption("Клацніть крок — і він стає підпунктом: дерево будь-якої глибини", 0);
    await click(app.locator(".step-bubble").filter({ hasText: "Звірити розміри з ескізом" }).last(), 1200);
    for (const line of ["Дах ширший на 2 см — підрізати", "Узгодити колір глазурі з дизайнеркою"]) {
      await type(line, 45);
      await page.keyboard.press("Enter");
      await wait(1000);
    }
    await caption("Кроки й підпункти видно і в стрічці, і деревом у панелі ліворуч", 0);
    await look(app.locator(".side-sub"), 4, 600);
    await snap("steps-tree");
    await page.keyboard.press("Escape");
    await wait(400);
    await page.keyboard.press("Escape");
    await wait(700);
  });
  await step("marks", async () => {
    await caption("Позначки 🔥 ⭐ ❗ — щоб важливе не загубилось серед записів", 0);
    await click(label(mine(), "mark.edit"), 1000);
    for (const s of ["⭐", "❗"]) await click(app.locator(".modal .mark-pick").filter({ hasText: s }), 600);
    await wait(600);
    await click(app.locator(".modal .btn.primary"), 1800);
  });
  await step("emoji and photo", async () => {
    await caption("Емодзі й фото — прямо в запис, як у звичному месенджері", 0);
    await click(app.locator("textarea.composer-text"), 300);
    await type("Кава з дизайнеркою — обрали колір глазурі ", 40);
    await click(app.locator(`button[aria-label="${T("chat.emoji")}"]`), 900);
    await click(app.locator(".emoji-picker input"), 300);
    await type("кава", 90);
    await wait(900);
    await click(app.locator(".emoji-grid button").first(), 700);
    await page.keyboard.press("Escape").catch(() => {});
    await wait(300);
    const chooser = page.waitForEvent("filechooser", { timeout: 6000 });
    await click(app.locator(`button[aria-label="${T("chat.attachPhoto")}"]`), 200);
    await (await chooser).setFiles(new URL("../media/banner.jpg", import.meta.url).pathname);
    await wait(1800);
    await click(app.locator("textarea.composer-text"), 200);
    await page.keyboard.press("Enter");
    await wait(2600);
    await snap("emoji-photo");
  });
  await step("table", async () => {
    await caption("Таблиця з Excel, сторінки чи документа так і лишається таблицею", 0);
    await click(app.locator("textarea.composer-text"), 300);
    await type("Замовлення на тиждень:", 45);
    await page.keyboard.press("Control+Enter");
    await app.evaluate(() => {
      const el = document.querySelector(".chat-main textarea");
      const dt = new DataTransfer();
      dt.setData(
        "text/plain",
        "Дата\tЗамовник\tЩо спекти\n17.12\tКав'ярня «Приклад»\t40 пиріжків з маком\n18.12\tПані Вигадана\tТорт №118\n19.12\tШкола гончарів\tПряники, 3 коробки",
      );
      el.dispatchEvent(new ClipboardEvent("paste", { clipboardData: dt, bubbles: true, cancelable: true }));
    });
    await wait(1600);
    await page.keyboard.press("Enter");
    await wait(900);
    await look(app.locator(".chat-main .msg-md table").last().locator("tr"), 4, 450);
    await snap("table");
  });

  // Planner
  await step("planner month", async () => {
    await nav("nav.planner", "Планер на місяць: подію просто перетягніть на інший день");
    const ev = app.locator(".plan-ev").filter({ hasText: "Зустріч з дизайнеркою" }).first();
    const from = await ev.boundingBox();
    const target = await app.evaluate(() => {
      const e = [...document.querySelectorAll(".plan-ev")].find((x) => x.textContent.includes("Зустріч з дизайнеркою"));
      const cells = [...document.querySelectorAll(".plan-cell")];
      const i = cells.findIndex((c) => c.contains(e));
      const r = cells[Math.max(0, i - 1)].getBoundingClientRect();
      return { x: r.left + r.width / 2, y: r.top + r.height * 0.7 };
    });
    // The app frame's coordinates match the page's (the frame sits in the stage's top-left corner).
    await moveTo(from.x + from.width / 2, from.y + from.height / 2);
    await wait(300);
    await page.mouse.down();
    await moveTo(target.x, target.y, 14);
    await wait(200);
    await page.mouse.up();
    await wait(2200);
  });
  await step("planner week", async () => {
    await caption("…а на тиждень — з годинами", 0);
    await click(app.getByRole("button", { name: T("plan.week"), exact: true }), 900);
    await look(app.locator(".plan-ev"), 3, 600);
    await snap("planner-week");
    await click(app.getByRole("button", { name: T("plan.month"), exact: true }), 1200);
  });
  await step("event", async () => {
    await caption("Повтор і кілька нагадувань — в одному вікні події", 0);
    await click(app.locator(".plan-ev").filter({ hasText: "Дзвінок з фотографом" }).first(), 1400);
    // One more reminder — 1 hour before: number, unit, "Add reminder".
    await click(app.locator(`.modal input[type=number][aria-label="${T("ev.reminders")}"]`), 200);
    await page.keyboard.press("Control+A");
    await type("1", 120);
    const unit = app.locator(".modal select").filter({ has: app.locator('option[value="hour"]') });
    await point(unit);
    await unit.selectOption("hour");
    await wait(600);
    await click(app.locator(".modal").getByRole("button", { name: T("ev.addReminder") }), 900);
    const rep = app.locator(".modal select").filter({ has: app.locator('option[value="weekly"]') });
    await point(rep);
    await rep.selectOption("weekly");
    await wait(1200);
    await snap("event-dialog");
    await click(app.locator(".modal .btn.primary").last(), 1400);
  });
  await step("start working", async () => {
    await caption("Подію можна почати виконувати — піде таймер, а в чаті з'явиться запис", 0);
    await click(app.locator(`[aria-label="${T("ev.startWork")}: Дзвінок з фотографом"]`), 1500);
    await nav("nav.chat");
    await point(app.locator(".chat-main").getByText("Дзвінок з фотографом").first()).catch(() => {});
    await wait(1500);
    await snap("event-in-chat");
  });
  // Report
  await step("report", async () => {
    await nav("nav.report", "Звіт за день пишеться сам — з усього, що ви записали");
    await look(app.locator(".page section li"), 5, 450);
    await snap("report");
    await caption("«Показати деталі» — і в звіті все дерево кроків", 0);
    await click(app.getByText(T("rep.details")), 1600);
    await look(app.getByText("Звірити розміри з ескізом"), 1, 700);
    await point(app.getByText("Дах ширший на 2 см").last()).catch(() => {});
    await wait(1500);
    await click(app.getByText(T("rep.details")), 1200);
  });
  await step("report editing", async () => {
    await caption("Звіт можна підправити руками — кожна версія зберігається", 0);
    await click(app.getByRole("button", { name: T("rep.edit") }), 1400);
    // Cursor at the end of the first report item, append a note.
    const first = app.locator("[contenteditable=true] li p").first();
    const b = await first.boundingBox();
    await moveTo(b.x + b.width + 6, b.y + b.height / 2);
    await app.evaluate(() => {
      const p = document.querySelector("[contenteditable=true] li p");
      p.closest("[contenteditable=true]").focus();
      const s = getSelection();
      s.selectAllChildren(p);
      s.collapseToEnd();
    });
    await type(" — усе за планом", 60);
    await wait(900);
    await click(app.getByRole("button", { name: T("rep.done") }), 1600);
    await click(app.locator(`button[aria-label="${T("rep.history")}"]`), 1900);
    await snap("report-history");
    await page.keyboard.press("Escape");
    await wait(700);
  });
  await step("copy report", async () => {
    await caption("Одна кнопка — і звіт у буфері: для листа, месенджера чи Word", 0);
    await click(app.locator(`button[aria-label="${T("rep.copy")}"]`), 2100);
  });
  await step("processes", async () => {
    await nav("nav.processes", "«Процеси» — усі задачі й події з їхніми кроками в одному місці");
    await click(
      app.locator(".page section button.content-card").filter({ hasText: "Пряниковий будиночок" }).first(),
      900,
    );
    await look(app.locator("ol > li.content-card"), 4, 550);
    await snap("processes");
  });
  // The main window and the reminder show the same time: a quarter of an hour before the event.
  await go("page=planner&clock=14:45");
  await step("reminders", async () => {
    await caption("Нагадування спливає в кутку екрана — навіть коли вікно згорнуте", 0);
    await page.evaluate((b) => {
      const r = document.getElementById("rem");
      r.src = `${b}?rec=1&clock=14:45&x=1#/reminder/reminder-event-1-1`;
      r.style.display = "block";
    }, BASE);
    await frame("rem").locator("button").first().waitFor({ timeout: 15000 });
    await wait(600);
    await page.evaluate(() => document.getElementById("rem").classList.add("on"));
    await wait(1300);
    await look(frame("rem").locator("button"), 3, 650);
    await snap("reminder");
    await page.evaluate(() => document.getElementById("rem").classList.remove("on"));
    await wait(600);
    await page.evaluate(() => {
      document.getElementById("rem").style.display = "none";
    });
  });
  await go("page=stats&statsPeriod=day&clock=18:05");
  await step("stats", async () => {
    await caption("Куди пішов день — на шкалі видно кожну задачу", 700);
    await look(app.locator(".day-tl-bar"), 4, 650);
    await snap("stats-day");
    await caption("За тиждень і місяць — без ручних таблиць", 0);
    await click(app.getByRole("button", { name: T("stats.range.week"), exact: true }), 2000);
    await click(app.getByRole("button", { name: T("stats.range.month"), exact: true }), 2200);
  });
}

// ── 3. Notes ────────────────────────────────────────────────────────────────────────────────────────────────────
if (act(3)) {
  await go("page=chat");
  await step("to notes", async () => {
    await caption("Важливий запис — у нотатки однією кнопкою", 0);
    const card = app.locator(".msg-wrap").filter({ hasText: "Рецепт: хліб на заквасці" }).last();
    await point(card);
    await wait(500);
    await click(label(card, "chat.toNotes"), 2200);
  });
  await go("page=notes&note=n3");
  await step("notes tree", async () => {
    await caption("Нотатки — деревом, з іконками, посиланнями між собою й тегами", 0);
    await point(app.locator(".note-body").getByText("Чому не підійшло тісто").first()).catch(() => {});
    await wait(1800);
    await click(app.locator(".notes-list .note-row").filter({ hasText: "Чому не підійшло тісто" }).first(), 1500);
    await click(app.locator(".notes-list .note-row").filter({ hasText: "Меню" }).first().locator(".note-twisty"), 900);
    await click(app.locator(".notes-list .note-row").filter({ hasText: "Сезонні смаколики" }).first(), 2600);
  });
  await step("template", async () => {
    await caption("Шаблон «Протокол наради» — одразу з сьогоднішньою датою", 0);
    await click(app.locator(".notes-tpl-btn"), 1200);
    await click(app.locator(".modal").getByText("Протокол наради").first(), 2800);
    await snap("note-template");
  });
  await step("banner", async () => {
    await caption("Банер, таблиці, чеклисти, фото — як у звичайному документі", 0);
    await click(
      app.locator(".notes-list .note-row").filter({ hasText: "Особисте" }).first().locator(".note-twisty"),
      900,
    );
    await click(app.locator(".notes-list .note-row").filter({ hasText: "Ідеї подарунків" }).first(), 2600);
    await click(app.locator(".notes-list .note-row").filter({ hasText: "Рецепт: житній хліб" }).first(), 2400);
  });
  await step("versions and md", async () => {
    await click(app.locator(".notes-list .note-row").filter({ hasText: "Графік пекарні" }).first(), 900);
    await caption("Кожна зміна — у версіях; відкотитись можна будь-коли", 0);
    await click(app.locator(".note-history-btn"), 2000);
    await page.keyboard.press("Escape");
    await wait(600);
    await caption("А зберігати можна звичайними файлами .md — як в Obsidian", 0);
    await click(app.locator(".notes-more-btn"), 900);
    await look(app.locator(".popover .menu-item"), 5, 400);
    await page.keyboard.press("Escape");
    await wait(500);
  });
}

// ── 4. Flow and agents ─────────────────────────────────────────────────────────────────────────────────────────
const CLAUDE =
  "\x1b[1;38;5;173m✻ Claude Code\x1b[0m\r\n\x1b[2m  ~/Проєкти/Сайт пекарні\x1b[0m\r\n\r\n> Додай на сайт кнопку «Повторити замовлення»\r\n\r\n";
const CLAUDE_OUT =
  "\x1b[38;5;114m●\x1b[0m Читаю src/pages/Orders.tsx і src/lib/cart.ts…\r\n" +
  "\x1b[38;5;114m●\x1b[0m \x1b[1mUpdate\x1b[0m(src/pages/Orders.tsx)\r\n  ⎿  Додано 18 рядків, прибрано 2\r\n" +
  "\x1b[38;5;114m●\x1b[0m \x1b[1mBash\x1b[0m(npm test)\r\n  ⎿  \x1b[32m✓ 86 тестів пройдено\x1b[0m\r\n\r\n" +
  "Готово: кнопка є біля кожного минулого замовлення.\r\nОдне натискання — і кошик повний.\r\n";
if (act(4)) {
  await go("page=flow&chan=2&theme=dark");
  await step("channels", async () => {
    await caption("Термінали й ШІ-агенти — Claude Code, Codex, Gemini — кожен у теці свого проєкту", 0);
    await point(app.locator(".flow-channels .flow-channel").first());
    await wait(1300);
    await point(app.locator(".flow-channels .flow-channel").nth(3));
    await wait(1400);
  });
  await step("agent typing", async () => {
    await demo(app, (d, s) => d.screen(1, s), CLAUDE);
    await caption("Агент працює у справжньому терміналі — видно кожен його крок", 0);
    await click(app.locator(".flow-channels .flow-channel").first(), 1200);
    await demo(app, (d, s) => d.agentType(1, s, 70), CLAUDE_OUT);
    await wait(2400);
    await snap("flow-typing");
  });
  await step("waiting", async () => {
    await demo(app, (d) => d.waiting(2, true));
    await caption("Агент чекає на вашу відповідь — його канал підсвічується", 600);
    await look(app.locator(".flow-channels .flow-channel").nth(1), 1, 1700);
    await caption("Ctrl+1…9 — миттєво до потрібного каналу", 0);
    await page.keyboard.press("Control+2");
    await wait(2600);
    await page.keyboard.press("Control+1");
    await wait(1400);
  });
  await step("changes and costs", async () => {
    await caption("Що агент змінив за сесію…", 0);
    await click(app.getByRole("button", { name: T("diff.button"), exact: true }), 2300);
    await snap("flow-diff");
    await click(app.getByRole("button", { name: T("common.close"), exact: true }), 700);
    await caption("…і скільки це коштувало", 0);
    await click(app.getByRole("button", { name: T("cost.button") }), 800);
    await look(app.locator(".flow-main table tr, .card table tr"), 4, 450);
    await click(app.getByRole("button", { name: T("common.close"), exact: true }).first(), 700).catch(() =>
      page.keyboard.press("Escape"),
    );
  });
  await step("search", async () => {
    await caption("Пошук у всіх розмовах з агентами — знайдеться навіть давнє", 0);
    await click(app.locator(`button[title^="${T("search.button")}"]`), 1000);
    await type("замовлення", 90);
    await wait(1800);
    await click(app.locator(".search-hits li").first(), 2300);
    await snap("flow-search");
    await page.keyboard.press("Escape");
    await wait(400);
    await click(app.getByRole("button", { name: T("common.close"), exact: true }).first(), 900).catch(() => {});
  });
  await step("channel text", async () => {
    await caption("Уся історія каналу простим текстом — і «Копіювати все»", 0);
    await click(app.locator(`.flow-head button[aria-label="${T("flow.text")}"]`), 1700);
    await click(app.getByRole("button", { name: T("flow.copyAll") }), 1800);
    await page.keyboard.press("Escape");
    await wait(600);
  });
  await go("page=stats&statsView=agents&statsPeriod=day&clock=18:05");
  await step("agents in stats", async () => {
    await caption("Час агентів рахується окремо — до вашого звіту й часу він не потрапляє", 700);
    await look(app.locator("table tbody tr, .day-tl-bar"), 5, 600);
    await snap("stats-agents");
  });
}

// ── 5. Sync and phone ─────────────────────────────────────────────────────────────────────────────────────────
if (act(5)) {
  await go("page=settings&tab=4");
  await step("devices", async () => {
    await caption("Синхронізація: усі ваші пристрої — в одному списку", 500);
    await look(app.locator(".settings-body").getByText(/^(Робочий ПК|Телефон|Ноутбук)/), 3, 700);
    await caption("Новий телефон — один QR-код з ПК, без паролів і облікових записів", 0);
    await click(app.getByRole("button", { name: T("sync.addDevice") }), 2500);
    await snap("sync-qr");
    await page.keyboard.press("Escape");
    await wait(600);
  });
  await step("desktop and phone", async () => {
    // Both windows load off camera.
    cut(true);
    await layout("duo");
    await go("page=chat", "app", ".topbar", "", true);
    await go("page=chat&side=0", "phone");
    await warm("phone", ["nav.chat", "nav.planner", "nav.notes", "nav.report"]);
    await caption("Пишете на ПК — запис за мить уже в телефоні", 0);
    await click(app.locator("textarea.composer-text"), 300);
    await type("Порахувати пряники на полиці", 55);
    await wait(400);
    await page.keyboard.press("Enter");
    await wait(2600);
    await phone
      .locator(".chat-main .page")
      .evaluate((el) => el.scrollTo({ top: el.scrollHeight, behavior: "smooth" }))
      .catch(() => {});
    await wait(1600);
    await caption("Таймер, запущений на ПК, видно в телефоні — і зупинити можна звідти", 0);
    await click(
      label(app.locator(".msg-wrap").filter({ hasText: "Порахувати пряники на полиці" }).last(), "chat.startTimer"),
      1800,
    );
    await click(
      label(phone.locator(".msg-wrap").filter({ hasText: "Порахувати пряники на полиці" }).last(), "tasks.pause"),
      2200,
    );
    await snap("duo");
  });
  await step("phone sections", async () => {
    await caption("У телефоні — чат, планер, нотатки; вхід — відбитком пальця", 0);
    await click(phone.locator(`.nav-item[title="${T("nav.planner")}"]`), 2400);
    await click(phone.locator(`.nav-item[title="${T("nav.notes")}"]`), 2400);
    await click(phone.locator(`.nav-item[title="${T("nav.report")}"]`), 2400);
  });
  await step("hosting from PC", async () => {
    await layout("desk");
    await go("page=settings&tab=4&hub=1");
    await caption("Без чужих хмар: свій сервер або просто ваш ПК — усе зашифровано", 700);
    await look(
      app.locator(".settings-body").getByText(/^(Роздає синхронізацію|Додати пристрій|Телефон|Ноутбук)/),
      3,
      450,
    );
    for (let i = 0; i < 6; i++) {
      await page.mouse.wheel(0, 60);
      await wait(180);
    }
    await wait(700);
    await snap("hub");
  });
}

// ── 6. Security, languages, help ──────────────────────────────────────────────────────────────────────────────
if (act(6)) {
  await go("locked=1", "app", ".auth");
  await step("password", async () => {
    await caption("Профіль під паролем — без нього дані не прочитати навіть з диска", 0);
    await click(app.locator('.auth input[type="password"]'), 300);
    await type("демо-пароль", 70);
    await wait(500);
    await page.keyboard.press("Enter");
    // The page after the sign-in loads piece by piece: splice straight to the finished one.
    await wait(250);
    cut(true);
    await app.locator(".chat-main .msg-wrap").nth(5).waitFor({ timeout: 15000 });
    await app.evaluate(() => document.fonts.ready);
    await wait(1200);
    cut(false);
    await look(app.locator(".chat-main .msg-card"), 8, 120);
    await wait(900);
  });
  await step("languages", async () => {
    await caption("12 мов інтерфейсу — зокрема арабська, справа наліво", 0);
    for (const p of ["lang=en&page=chat", "lang=ja&page=planner", "lang=ar&page=chat"]) {
      await go(p, "app", ".topbar", null);
      await wait(1900);
    }
  });
  await go("page=report");
  await step("help", async () => {
    await caption("F1 — довідка саме для тієї сторінки, на якій ви зараз", 0);
    await page.keyboard.press("F1");
    await wait(1500);
    await moveTo(VW - 240, SH / 2);
    for (let i = 0; i < 8; i++) {
      await page.mouse.wheel(0, 70);
      await wait(230);
    }
    await wait(700);
    await snap("help");
    await page.keyboard.press("F1");
    await wait(500);
  });
}

// ── 7. Themes ───────────────────────────────────────────────────────────────────────────────────────────────────
if (act(7)) {
  await go("page=chat&style=a&theme=light");
  await step("dark light", async () => {
    await caption("Темна й світла теми — одним натисканням", 0);
    await click(app.locator(".mode-toggle"), 2200);
    await click(app.locator(".mode-toggle"), 1600);
  });
  const groups = [
    [
      "Спокійні: «М'яка глина», «Графіт», «Гібрид»",
      [
        ["a", "dark", "page=notes&note=n3"],
        ["b", "light", "page=planner"],
        ["c", "dark", "page=report&details=1"],
      ],
    ],
    [
      "Неонові: «Кіберморф», «Дизель», «Матриця»",
      [
        ["cyber", "dark", "page=flow&chan=2"],
        ["diesel", "light", "page=chat"],
        ["matrix", "dark", "page=stats&statsPeriod=day&clock=18:05"],
      ],
    ],
    [
      "Світло й вітражі: «Матове скло», «Собор», «Геральдика»",
      [
        ["glass", "light", "page=notes&note=n8"],
        ["cathedral", "dark", "page=chat"],
        ["heraldic", "light", "page=report"],
      ],
    ],
    [
      "Казкові: «Гримуар», «Крижана цитадель», «Зимовий ліс»",
      [
        ["grimoire", "dark", "page=planner"],
        ["citadel", "light", "page=chat"],
        ["winter", "dark", "page=notes&note=n3"],
      ],
    ],
  ];
  await step("12 styles", async () => {
    for (const [cap, list] of groups) {
      for (const [i, [s, th, p]] of list.entries()) {
        await go(`${p}&style=${s}&theme=${th}`, "app", ".topbar", i === 0 ? cap : null);
        await wait(1500);
      }
    }
    await snap("styles");
  });
  const swirl = async (ms) => {
    const t0 = Date.now();
    let a = 0;
    while (Date.now() - t0 < ms) {
      a += 0.35;
      await moveTo(VW / 2 + Math.cos(a) * 420, SH / 2 + Math.sin(a * 1.3) * 220, 30);
    }
  };
  await go("page=chat&style=glass&theme=dark");
  await step("cursor light", async () => {
    await caption("У «Матовому склі» й «Гримуарі» світло йде за курсором", 0);
    await swirl(3600);
    await go("page=flow&chan=1&style=grimoire&theme=dark", "app", ".topbar", null);
    await swirl(4200);
  });
  await step("moods", async () => {
    for (const [m, cap] of [
      ["fog", "«Зимовий ліс»: туман…"],
      ["frost", "…іній…"],
      ["dusk", "…і сутінки"],
    ]) {
      await go(`page=chat&style=winter&theme=dark&mood=${m}`, "app", ".topbar", cap);
      await wait(1900);
    }
  });
  await go("page=chat&style=citadel&theme=dark");
  await step("frost", async () => {
    await moveTo(VW / 2, SH + 40); // cursor on the caption strip, outside the app: "user is idle"
    await caption("«Крижана цитадель»: поки ви не працюєте, в кутах наростає іній", 0);
    await demo(app, (d) => d.idle(true));
    await wait(3400);
    await snap("citadel-frost");
  });
}

// ── 8. Finale ───────────────────────────────────────────────────────────────────────────────────────────────────
if (act(8)) {
  await go("page=report&details=1&style=a&theme=light");
  await step("finale", async () => {
    await caption("Пишете, як у месенджер, — а день сам складається у звіт", 500);
    await look(app.locator(".page section li"), 6, 420);
    await card(
      `<img src="/docs/img/logo.png" alt=""><div class="big">Workflowice</div><div class="sub">Linux · Windows · Android</div>`,
    );
    await caption("Workflowice — робочий день в одному вікні", 3600);
    await snap("final");
  });
}
await caption("", 500);
process.exit(await R.finish());
