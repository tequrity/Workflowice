// Instagram story / Reel (~40 s, 1080×1920, 30 fps, silent), in Ukrainian or English: a quick cut through the app,
// one feature per 2–4 s. Desktop scenes show the whole window on top and, under it, the part the caption is about,
// enlarged (a second copy of the same page, framed on that part; a box on the window marks where it is). Phone scenes
// fill the frame. Page is 540×960 CSS pixels at density 2; Instagram covers the top ~250 and bottom ~350 px of the
// frame, so captions start below the top band and nothing important goes into the bottom band.
// Usage: node e2e/video/story.mjs <demo URL> <chrome> <dir> <uk|en>.
import { startRecorder } from "./recorder.mjs";

const [BASE, CHROME, OUT, LANG = "uk"] = process.argv.slice(2);
if (!BASE || !CHROME || !OUT || !["uk", "en"].includes(LANG)) {
  console.error("node e2e/video/story.mjs <demo URL> <chrome> <dir> <uk|en>");
  process.exit(2);
}
const UK = LANG === "uk";
const VW = 540,
  VH = 960,
  TOP = 126,
  CAP = 92,
  ST = TOP + CAP + 4,
  SH = 786 - ST,
  SIDE = 16,
  BW = VW - 2 * SIDE,
  DW = 1100,
  DH = 760,
  K = BW / DW,
  WH = Math.round(DH * K),
  GAP = 10,
  ZH = SH - WH - GAP,
  PSIDE = 40;

const wrapper = `<!doctype html><html><head><meta charset="utf-8"><style>
html,body{margin:0;width:${VW}px;height:${VH}px;overflow:hidden;font-family:'Noto Sans',system-ui,sans-serif;
  background:radial-gradient(700px 520px at 50% 34%,#22295a 0%,#0b0d12 76%)}
#demo-caption{position:absolute;left:0;right:0;top:${TOP}px;height:${CAP}px;display:flex;align-items:center;justify-content:center;padding:0 22px;
  box-sizing:border-box;color:#fff;font:800 27px/1.18 'Noto Sans',system-ui,sans-serif;text-align:center;letter-spacing:-.2px;opacity:0;transition:opacity .2s}
#demo-caption em{font-style:normal;color:#8fb0ff}
#stage{position:absolute;left:0;top:${ST}px;width:${VW}px;height:${SH}px}
.box{position:absolute;left:${SIDE}px;width:${BW}px;border-radius:14px;overflow:clip;background:#0f1218;
  box-shadow:0 0 0 2px #2a2e37,0 12px 32px rgba(0,0,0,.5);opacity:0;transition:opacity .2s}
#winbox{top:0;height:${WH}px}
#zoombox{top:${WH + GAP}px;height:${ZH}px;box-shadow:0 0 0 2px #8fb0ff,0 12px 32px rgba(0,0,0,.5)}
#app,#zoom{position:absolute;left:0;top:0;width:${DW}px;height:${DH}px;border:0;transform-origin:0 0}
#app{transform:scale(${K})}
#zoom{transition:transform .45s cubic-bezier(.4,0,.2,1)}
#hl{position:absolute;border:2px solid #8fb0ff;border-radius:6px;box-shadow:0 0 0 999px rgba(5,8,20,.28);opacity:0;
  transition:all .45s cubic-bezier(.4,0,.2,1);pointer-events:none}
#phonebox{position:absolute;left:${PSIDE}px;top:0;width:${VW - 2 * PSIDE}px;height:${SH}px;opacity:0;transition:opacity .2s}
#phone{width:100%;height:100%;border:0;border-radius:24px;background:#fff;box-shadow:0 0 0 2px #2a2e37,0 16px 40px rgba(0,0,0,.5)}
#card{position:absolute;inset:0;display:flex;opacity:0;align-items:center;justify-content:center;flex-direction:column;gap:14px;color:#f4f6fa;text-align:center;transition:opacity .2s}
#card img{width:104px;height:auto}
#card .big{font:800 46px/1.1 'Noto Sans',system-ui,sans-serif;letter-spacing:-.5px}
#card .sub{font:600 24px/1.3 'Noto Sans',system-ui,sans-serif;color:#d6ddf0;padding:0 26px}
#card .list{font:600 19px/1.55 'Noto Sans',system-ui,sans-serif;color:#b9c6e4}
#card .url{font:800 25px/1.2 'Noto Sans',system-ui,sans-serif;color:#8fb0ff;margin-top:6px}
#card .small{font:500 19px/1.4 'Noto Sans',system-ui,sans-serif;color:#9fb0d0}
</style></head><body>
<div id="demo-caption"></div>
<div id="stage">
  <div id="winbox" class="box"><iframe name="app" id="app" src="about:blank"></iframe><div id="hl"></div></div>
  <div id="zoombox" class="box"><iframe name="zoom" id="zoom" src="about:blank"></iframe></div>
  <div id="phonebox"><iframe name="phone" id="phone" src="about:blank"></iframe></div>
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
  lang: LANG,
  wrapper,
  baseParams: `rec=1&clock=12:20&lang=${LANG}`,
});
const { page, frame, cut, wait, caption, click, type, snap, step, go, warm, T } = R;
const app = frame("app");
const zoomF = frame("zoom");
const phone = frame("phone");
const desks = [app, zoomF];

/** What is shown: "split" — the window with its enlarged part, "phone" — the phone filling the frame, "card". */
const show = (what) =>
  page.evaluate((w) => {
    for (const [id, on] of [
      ["winbox", w === "split"],
      ["zoombox", w === "split"],
      ["phonebox", w === "phone"],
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
const demoIn = (f, fn, ...args) =>
  f.evaluate(([src, a]) => new Function("d", "a", `return (${src})(d, ...a)`)(window.__demo, a), [fn.toString(), args]);
/** The same demo call in both copies of the desktop page, so the window and its enlarged part stay alike. */
const demo = (fn, ...args) => Promise.all(desks.map((f) => demoIn(f, fn, ...args)));
/** A click in both copies (no cursor: the frames are scaled). */
const tapBoth = (sel, nth = 0) =>
  Promise.all(
    desks.map((f) =>
      f
        .locator(sel)
        .nth(nth)
        .evaluate((el) => el.click()),
    ),
  );
/** Both copies open the same page; the scene starts once both have drawn it. */
const goDesk = async (params, ready, cap) => {
  await go(params, "zoom", ready, cap, true);
  await go(params, "app", ready, null, true);
};
/** The enlarged part: the region of the page around an element, w wide (0 — the element's width plus margins), and
 *  the box on the window that marks it. The element is scrolled into view in both copies first. */
const focus = async (sel, w = 0, { x = -12, y = -12, bottom = false } = {}, animate = true) => {
  for (const f of desks)
    await f
      .locator(sel)
      .first()
      .evaluate((el) => el.scrollIntoView({ block: "center" }));
  // bottom: the region ends at the element's bottom edge (the newest entries of a chat), otherwise starts at its top.
  const g = await zoomF.evaluate(
    ([s, width, dx, dy, end, ratio]) => {
      const q = document.querySelector(s).getBoundingClientRect();
      const w2 = width || q.width - 2 * dx;
      const top = end ? q.bottom - w2 * ratio + dy : q.top + dy;
      return { x: Math.max(0, q.left + dx), y: Math.max(0, top), w: w2 };
    },
    [sel, w, x, y, bottom, ZH / BW],
  );
  await page.evaluate(
    ([r, on, bw, zh, k]) => {
      const z = bw / r.w;
      const el = document.getElementById("zoom");
      el.style.transition = on ? "" : "none";
      el.style.transform = `translate(${-r.x * z}px, ${-r.y * z}px) scale(${z})`;
      const hl = document.getElementById("hl");
      hl.style.transition = on ? "" : "none";
      Object.assign(hl.style, {
        left: `${r.x * k}px`,
        top: `${r.y * k}px`,
        width: `${r.w * k}px`,
        height: `${(zh / z) * k}px`,
        opacity: "1",
      });
      void el.offsetWidth;
    },
    [g, animate, BW, ZH, K],
  );
};
/** The button looks pressed for a moment before the click, so the viewer sees what was tapped. */
const pressBoth = async (sel) => {
  const style = (on) =>
    Promise.all(
      desks.map((f) =>
        f
          .locator(sel)
          .first()
          .evaluate((el, p) => {
            el.style.transition = "transform .12s, filter .12s";
            el.style.transform = p ? "scale(.9)" : "";
            el.style.filter = p ? "brightness(1.4)" : "";
          }, on),
      ),
    );
  await style(true);
  await wait(240);
  await style(false);
  await wait(100);
  await tapBoth(sel);
};
const pulse = (f, sel, nth) =>
  f
    .locator(sel)
    .nth(nth)
    .evaluate((el) =>
      el.animate(
        [{ transform: "scale(1)" }, { transform: "scale(1.06)", filter: "brightness(1.5)" }, { transform: "scale(1)" }],
        { duration: 600, iterations: 2 },
      ),
    );
/** A quick cut through several phone screens: each is drawn off camera and shown for ms. */
const burst = async (list, cap, ms) => {
  for (const [i, p] of list.entries()) {
    await go(p, "phone", ".topbar", i ? null : cap, true);
    if (!i) await show("phone");
    cut(false);
    await wait(ms);
  }
};
/** Text put into a field of both copies at once (no letter-by-letter typing: it only costs time on camera). */
const fillBoth = (sel, v) =>
  Promise.all(
    desks.map((f) =>
      f
        .locator(sel)
        .first()
        .evaluate((el, value) => {
          Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value").set.call(el, value);
          el.dispatchEvent(new Event("input", { bubbles: true }));
        }, v),
    ),
  );
/** The chat field of the enlarged copy shows what is typed in the window, without sending it from there. */
const mirrorDraft = (v) =>
  zoomF
    .locator("textarea.composer-text")
    .first()
    .evaluate((el, value) => {
      Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value").set.call(el, value);
      el.dispatchEvent(new Event("input", { bubbles: true }));
    }, v);

const L = UK
  ? {
      hook: "Агенти, задачі, звіти —<br><em>в одному вікні</em>",
      agents: "Claude Code, Codex, Gemini —<br>у <em>справжніх терміналах</em>",
      waiting: "Видно, <em>хто з агентів</em><br><em>чекає на тебе</em>",
      own: "<em>Своя модель</em> на ПК —<br>без хмари, з твого дозволу",
      chat: "Пишеш, що робиш, —<br><em>таймер</em> одним дотиком",
      steps: "Кроки складаються<br><em>в дерево</em>",
      report: "Звіт за день<br><em>пишеться сам</em>",
      planner: "<em>Планувальник</em>:<br>місяць, тиждень, день",
      notes: "<em>Нотатки</em> з посиланнями<br>одна на одну",
      stats: "Куди пішов час —<br><em>статистика</em>",
      sync: "Пишеш на ПК…",
      sync2: "…і воно вже <em>на телефоні</em>.<br>Із шифруванням",
      themes: "<em>12 стилів</em>,<br>темна й світла тема",
      sub: "Твій робочий день в одному вікні",
      list: "ШІ-агенти · своя модель · таймер<br>звіти · планувальник · нотатки",
      small: "Безкоштовно · відкритий код<br>Linux · Windows · Android",
      final: "Безкоштовно.<br><em>Встанови сьогодні</em>",
      task: "Спекти пряниковий будиночок",
      steps2: ["Стіни й дах", "Глазур за ескізом"],
      synced: "Порахувати пряники",
      request: "> Додай кнопку «Замовити ще раз»\r\n  на сайт\r\n\r\n",
      out:
        "\x1b[38;5;114m●\x1b[0m Читаю src/pages/Orders.tsx…\r\n\x1b[38;5;114m●\x1b[0m \x1b[1mUpdate\x1b[0m(src/pages/Orders.tsx)\r\n  ⎿  Додано 18 рядків\r\n" +
        "\x1b[38;5;114m●\x1b[0m \x1b[1mBash\x1b[0m(npm test)\r\n  ⎿  \x1b[32m✓ 86 тестів пройдено\x1b[0m\r\n\r\nГотово: кнопка є в кожному\r\nминулому замовленні.\r\n",
      question: "Перевір, чи бот не пише токен у журнал",
      found: "Так: `bot.py:12` пише токен у журнал під час запуску. Пропоную прибрати його з цього рядка.",
    }
  : {
      hook: "Agents, tasks, reports —<br><em>in one window</em>",
      agents: "Claude Code, Codex, Gemini<br>in <em>real terminals</em>",
      waiting: "See which agent<br><em>is waiting for you</em>",
      own: "<em>Your own model</em> on your PC —<br>no cloud, only with your OK",
      chat: "Type what you're doing —<br><em>a timer</em> in one tap",
      steps: "Steps grow<br><em>into a tree</em>",
      report: "Your daily report<br><em>writes itself</em>",
      planner: "<em>Planner</em>:<br>month, week, day",
      notes: "<em>Notes</em> that link<br>to each other",
      stats: "Where the time went —<br><em>stats</em>",
      sync: "Write on your PC…",
      sync2: "…it's already <em>on your phone</em>.<br>End-to-end encrypted",
      themes: "<em>12 styles</em>,<br>dark &amp; light",
      sub: "Your workday in one window",
      list: "AI agents · own model · timer<br>reports · planner · notes",
      small: "Free · open source<br>Linux · Windows · Android",
      final: "Free.<br><em>Get it today</em>",
      task: "Bake the gingerbread house",
      steps2: ["Walls and the roof", "Icing as in the sketch"],
      synced: "Count the gingerbread",
      request: "> Add an “Order again”\r\n  button to the website\r\n\r\n",
      out:
        "\x1b[38;5;114m●\x1b[0m Reading src/pages/Orders.tsx…\r\n\x1b[38;5;114m●\x1b[0m \x1b[1mUpdate\x1b[0m(src/pages/Orders.tsx)\r\n  ⎿  Added 18 lines\r\n" +
        "\x1b[38;5;114m●\x1b[0m \x1b[1mBash\x1b[0m(npm test)\r\n  ⎿  \x1b[32m✓ 86 tests passed\x1b[0m\r\n\r\nDone: every past order\r\nnow has the button.\r\n",
      question: "Check whether the bot writes its token to the log",
      found: "Yes: `bot.py:12` writes the token to the log at start-up. I suggest taking it out of that line.",
    };

// 0–2.5 s: hook — one screen in quickly changing styles.
await step("hook", async () => {
  await burst(
    [
      "style=cyber&theme=dark&page=chat&side=0",
      "style=grimoire&theme=dark&page=planner",
      "style=winter&theme=light&mood=frost&page=report",
      "style=glass&theme=dark&page=notes&side=0",
      "style=heraldic&theme=light&page=chat&side=0",
    ],
    L.hook,
    480,
  );
  await snap("hook");
});

// 3–7 s: agents in terminals: the whole Flow window, the terminal enlarged under it.
await step("agents", async () => {
  await goDesk("page=flow&chan=4&theme=dark&style=a", ".topbar, .flow-head", L.agents);
  await demo(
    (d, s) => d.screen(1, s),
    `\x1b[1;38;5;173m✻ Claude Code\x1b[0m\r\n\x1b[2m  ~/${UK ? "Проєкти/Сайт пекарні" : "Projects/Bakery website"}\x1b[0m\r\n\r\n${L.request}`,
  );
  await demo((d) => d.waiting(2, false));
  await tapBoth(".flow-channels .flow-channel");
  await wait(300);
  await focus(".flow-term", 470, { x: -6, y: -6 }, false);
  await show("split");
  cut(false);
  await wait(300);
  await demo((d, s) => d.agentType(1, s, 220), L.out);
  await wait(200);
  await snap("agents");
});

// 7–9.5 s: a channel starts waiting for the user and lights up in the list.
await step("waiting", async () => {
  await caption(L.waiting, 0);
  await focus(".flow-channels .flow-channel ~ .flow-channel", 400, { x: -14, y: -70 });
  await wait(500);
  await demo((d) => d.waiting(2, true));
  await Promise.all(desks.map((f) => pulse(f, ".flow-channels .flow-channel", 1)));
  await wait(1600);
  await snap("waiting");
});

// 9.5–14 s: the own agent searches the code, answers and asks before it changes a file.
await step("own", async () => {
  await goDesk("page=flow&chan=6&local=1&localFresh=1&theme=dark&style=a", ".local-agent", L.own);
  await focus(".local-feed", 0, { x: -10, y: -10 }, false);
  await show("split");
  cut(false);
  await fillBoth(".local-input textarea", L.question);
  await wait(450);
  await Promise.all(desks.map((f) => f.locator(".local-input textarea").first().press("Enter")));
  await demo((d, q) => d.local({ kind: "message", message: { role: "user", content: q } }), L.question);
  await demo((d) => d.local({ kind: "tool", name: "search" }));
  await wait(400);
  await demo((d) =>
    d.local({
      kind: "message",
      message: {
        role: "assistant",
        content: "",
        tool_calls: [{ id: "s1", type: "function", function: { name: "search", arguments: '{"pattern":"TOKEN"}' } }],
      },
    }),
  );
  await demo((d) =>
    d.local({
      kind: "message",
      message: { role: "tool", tool_call_id: "s1", content: 'bot.py:12: log.info(f"start with {TOKEN}")' },
    }),
  );
  for (const part of L.found.match(/.{1,12}/gsu)) {
    await demo((d, t) => d.local({ kind: "text", text: t }), part);
    await wait(30);
  }
  await demo(
    (d, t) =>
      d.local({
        kind: "message",
        message: {
          role: "assistant",
          content: t,
          tool_calls: [{ id: "s2", type: "function", function: { name: "edit_file", arguments: '{"path":"bot.py"}' } }],
        },
      }),
    L.found,
  );
  await demo((d) => d.local({ kind: "ask" }));
  await wait(300);
  await focus(".local-ask", 0, { x: -10, y: -10 });
  await wait(900);
  await snap("own");
  await pressBoth(".local-ask button.primary");
  await demo((d) => d.local({ kind: "done", stopped: false, usage: null }));
  await wait(500);
});

// 14–21 s: on the phone: chat → a timed task → steps → the report.
await go("page=chat&style=a&theme=light&side=0", "phone", ".topbar", L.chat, true);
await warm("phone", ["nav.chat", "nav.report"]);
await step("chat", async () => {
  await show("phone");
  cut(false);
  await click(phone.locator("textarea.composer-text"), 150);
  await type(L.task, 12);
  await page.keyboard.press("Enter");
  await wait(600);
  await click(label(phone.locator(".msg-wrap").filter({ hasText: L.task }).last(), "chat.startTimer"), 800);
  await snap("chat");
});
await step("steps", async () => {
  await caption(L.steps, 0);
  await click(phone.locator(".msg-wrap").filter({ hasText: L.task }).last().locator(".msg-card"), 400);
  for (const s of L.steps2) {
    await type(s, 12);
    await page.keyboard.press("Enter");
    await wait(250);
  }
  await wait(350);
  await page.keyboard.press("Escape");
  await snap("steps");
});
await step("report", async () => {
  await click(phone.locator(`.nav-item[title="${T("nav.report")}"]`), 0);
  await caption(L.report, 0);
  await wait(700);
  const box = phone.locator(".page").first();
  await box.evaluate((el) => el.scrollTo({ top: el.scrollHeight, behavior: "smooth" }));
  await wait(1000);
  await snap("report");
});

// 21–30 s: planner, notes and stats on the desktop.
await step("planner", async () => {
  await goDesk("page=planner&view=week&theme=light&style=glass", ".plan-week-body", L.planner);
  await focus(".plan-ev", 460, { x: -180, y: -40 }, false);
  await show("split");
  cut(false);
  await wait(800);
  await focus(".plan-ev", 460, { x: -40, y: -40 });
  await wait(1100);
  await snap("planner");
});
await step("notes", async () => {
  await goDesk("page=notes&note=n6&theme=dark&style=winter&mood=dusk", ".note-scroll", L.notes);
  await focus(".note-scroll", 520, { x: -10, y: -10 }, false);
  await show("split");
  cut(false);
  await wait(800);
  await focus(".note-scroll", 520, { x: -10, y: 70 });
  await wait(1100);
  await snap("notes");
});
await step("stats", async () => {
  await goDesk("page=stats&clock=18:05&statsPeriod=day&theme=dark&style=a", ".stats-kpis", L.stats);
  await focus(".stats-kpis", 0, { x: -10, y: -10 }, false);
  await show("split");
  cut(false);
  await wait(800);
  await focus(".stats-kpis ~ .content-card", 0, { x: -10, y: -10 });
  await wait(1100);
  await snap("stats");
});

// 30–35 s: an entry typed on the PC appears on the phone.
await step("sync", async () => {
  await go("page=chat&style=a&theme=dark&side=0", "phone", ".topbar", null, true);
  await goDesk("page=chat&style=a&theme=dark&side=0", ".topbar", L.sync);
  await focus(".chat-main", 0, { x: -8, y: -8, bottom: true }, false);
  await show("split");
  cut(false);
  const field = app.locator("textarea.composer-text").first();
  await field.focus();
  await wait(200);
  for (const ch of L.synced) {
    await field.pressSequentially(ch);
    await mirrorDraft(await field.inputValue());
    await wait(15);
  }
  // Only the window sends it: the enlarged copy gets the entry the way the phone does, through the demo sync.
  await mirrorDraft("");
  await field.press("Enter");
  await wait(700);
  await snap("sync-pc");
  await phone
    .locator(".chat-main .page")
    .evaluate((el) => el.scrollTo({ top: el.scrollHeight }))
    .catch(() => {});
  await Promise.all([caption(L.sync2, 0), show("phone")]);
  await wait(1500);
  await snap("sync");
});

// Styles: one quick burst.
await step("themes", async () => {
  await burst(
    [
      "style=cathedral&theme=dark&page=chat&side=0",
      "style=glass&theme=light&page=planner",
      "style=matrix&theme=dark&page=report",
      "style=citadel&theme=light&page=chat&side=0",
      "style=diesel&theme=dark&page=chat&side=0",
    ],
    L.themes,
    420,
  );
  await snap("themes");
});

await step("finale", async () => {
  await card(
    `<img src="/docs/img/logo.png" alt=""><div class="big">Workflowice</div><div class="sub">${L.sub}</div><div class="list">${L.list}</div><div class="small">${L.small}</div><div class="url">github.com/tequrity/Workflowice</div>`,
  );
  await caption(L.final, 0);
  await wait(250);
  await show("card");
  await wait(3300);
  await snap("final");
});
process.exit(await R.finish());
