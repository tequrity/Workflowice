// Demo mode for UI checks and screenshots: the UI runs in a regular browser against an in-memory fake core with made-up
// data. Not included in the app build.
// URL parameters: ?page=chat|report|processes|planner|stats|settings &theme=light|dark
// &lang=uk|en|de|fr|es|pt-BR|id|hi|bn|ar|ja|zh-CN (ar is right-to-left) &locked=1
import { demoRemote } from "./demo-remote";
import { openRemoteView, remoteLayout } from "./remote-layout";
import { mockConvertFileSrc, mockIPC } from "@tauri-apps/api/mocks";
import { DICTS, type Key } from "../src/i18n";
import { resolveLink } from "../src/lib/notes";
import { fromEn, toEn } from "./demo-en";
import VERSION_FILE from "../VERSION?raw";

// Version numbers in the demo follow the app: this one, the next one (the offered update) and the Android version code.
const VERSION = VERSION_FILE.trim();
const [MAJOR, MINOR, PATCH] = VERSION.split(".").map(Number);
const NEXT_VERSION = `${MAJOR}.${MINOR + 1}.0`;

const q = new URLSearchParams(location.search);
/** English made-up data (e2e/demo-en.ts): with the English UI or explicitly via ?data=en. */
const EN = (q.get("data") ?? q.get("lang")) === "en";
/** Promo video recording mode (e2e/demo-video.mjs): core events, change exchange between two pages, agent "typing". */
const REC = q.get("rec") === "1";
const DAY = 86_400_000;
// ?clock=16:20 (video recording): the page clock is set to this time on the nearest weekday, then runs normally. Otherwise
// in the morning the day's entries (9:00–11:45) would be "in the future", and on a weekend the day stats would be empty.
if (/^\d{1,2}:\d{2}$/.test(q.get("clock") ?? "")) {
  const [h, m] = q.get("clock")!.split(":").map(Number);
  const t = new Date();
  t.setHours(h, m, 0, 0);
  while (t.getDay() === 0 || t.getDay() === 6) t.setDate(t.getDate() - 1);
  const shift = t.getTime() - Date.now();
  const Real = Date;
  class Shifted extends Real {
    constructor(...a: unknown[]) {
      if (a.length) super(...(a as [number]));
      else super(Real.now() + shift);
    }
    static now() {
      return Real.now() + shift;
    }
  }
  window.Date = Shifted as DateConstructor;
}
// ?ua=android — as on a phone: the sections a phone does not have (Flow) are hidden.
if (q.get("ua") === "android")
  Object.defineProperty(navigator, "userAgent", { value: `${navigator.userAgent} Android`, configurable: true });
const pad = (n: number) => String(n).padStart(2, "0");
const dayKey = (d: Date) => `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
const now = new Date();
const today = dayKey(now);
const at = (h: number, m: number, d = now) => new Date(d.getFullYear(), d.getMonth(), d.getDate(), h, m).getTime();
/** The day n days away; a Sunday becomes the next working day away from today: the bakery is closed on Sundays. */
const dayAway = (n: number) => {
  const d = new Date(now.getFullYear(), now.getMonth(), now.getDate() + n);
  if (d.getDay() === 0) d.setDate(d.getDate() + (n < 0 ? -1 : 1));
  return d;
};
/** After 18:00 (the statistics pictures) the working day is over: tasks and events of the day have their final state. */
const LATE = now.getTime() >= at(18, 0);

const me = { id: "p1", login: "demo", name: "Демо Користувач", color: "#5b5ff0", createdAt: at(8, 0) - 120 * DAY };
const settings: Record<string, unknown> = {
  lang: q.get("lang") ?? "uk",
  appearance: {
    style: q.get("style") ?? "a",
    theme: q.get("theme") ?? "light",
    ...((
      {
        cyber: { accent: "#00e5ff", accent2: "#ff8a00" },
        diesel: { accent: "#ff2d55", accent2: "#ffb020" },
        matrix: { accent: "#00e060", accent2: "#d4ff3d" },
        glass: { accent: "#8ab4ff", accent2: "#ffd27a" },
        cathedral: { accent: "#e0182a", accent2: "#ffb347", glow: 0.7 },
        heraldic: { accent: "#c9a75f", accent2: "#d98f6a", glow: 0.35, texture: 0.6 },
        grimoire: { accent: "#a678ff", accent2: "#c8cfe0", glow: 0.7, texture: 0.7, effects: 0.7 },
        citadel: { accent: "#5fe3d4", accent2: "#a891ff", glow: 0.75, texture: 0.5, effects: 0.7 },
        winter: { accent: "#e8edf2", accent2: "#9fb4c6", glow: 0.3, effects: 0.6 },
        hunter: { accent: "#f0b878", accent2: "#c8443c", glow: 0.7, texture: 0.7, effects: 0.7 },
      } as Record<string, object>
    )[q.get("style") ?? ""] ?? {}),
    // ?mood=fog|frost|dusk — Winter forest mood; ?moodAuto=1 — "Mood by time of day".
    ...(["fog", "frost", "dusk"].includes(q.get("mood") ?? "") ? { mood: q.get("mood") } : {}),
    ...(q.get("moodAuto") === "1" ? { moodAuto: true } : {}),
    // ?accent=b9c0cc — custom accent (checks the themed style's preset accent pairs).
    ...(/^[0-9a-f]{6}$/i.test(q.get("accent") ?? "") ? { accent: `#${q.get("accent")}` } : {}),
    // ?effects=0 — theme effects strength 0 (section-switch measurement without motion).
    ...(q.get("effects") !== null ? { effects: Number(q.get("effects")) } : {}),
  },
  reportDetails: q.get("details") === "1",
  ...(q.get("statsView") ? { statsView: q.get("statsView") } : {}),
  // ?statsPeriod=day|week|month|90|custom — stats period; ?statsFrom=&statsTo= — custom.
  ...(q.get("statsPeriod") ? { statsPeriod: q.get("statsPeriod") } : {}),
  ...(q.get("statsFrom") && q.get("statsTo")
    ? { statsCustom: { from: q.get("statsFrom"), to: q.get("statsTo") } }
    : {}),
  // ?nav=wide — section bar with labels (icons only by default).
  navWide: q.get("nav") === "wide",
  // ?side=0 — process panel in chat hidden.
  chatSidebar: q.get("side") !== "0",
  // ?view=week — week view in the planner.
  plannerView: q.get("view") ?? "month",
  // ?note=id — open note (n2 — the bakery hours note).
  notesOpen: q.get("note") ?? "n2",
  notesExpanded: ["n1", "n3", "n6"],
  // Flow: projects folder and the open channel (?chan=id).
  flowRoot: "~/Проєкти",
  flowOpen: Number(q.get("chan") ?? 1),
  flowLogs: { dir: "~/Журнали агентів", keepDays: 90, maxMb: 0, maxFiles: 0, action: "delete" },
};

// Flow: channels and a mock terminal (the demo has no real process — only a snapshot of the agent's screen).
const ROOT = "~/Проєкти";
const channels = [
  {
    id: 1,
    name: "Сайт пекарні",
    dir: `${ROOT}/Сайт пекарні`,
    agent: "claude",
    command: "",
    position: 0,
    createdAt: 0,
    running: true,
    unread: false,
    tmux: true,
    exit: null as number | null,
    agentDark: q.get("agentDark") === "1" ? (true as boolean | null) : null,
  },
  {
    id: 2,
    name: "Бот замовлень",
    dir: `${ROOT}/Бот замовлень`,
    agent: "codex",
    command: "",
    position: 1,
    createdAt: 0,
    running: true,
    unread: true,
    waiting: true,
    exit: null,
  },
  {
    id: 3,
    name: "Дев-сервер",
    dir: `${ROOT}/Сайт пекарні`,
    agent: "custom",
    command: "npm run dev",
    position: 2,
    createdAt: 0,
    running: false,
    unread: false,
    exit: 1,
  },
  {
    id: 4,
    name: "Рецепти",
    dir: `${ROOT}/Рецепти`,
    agent: "gemini",
    command: "",
    position: 3,
    createdAt: 0,
    running: false,
    unread: false,
    exit: null,
  },
];
// ?chan=5 — a finished Claude channel: the "Control" card shows "Run again" next to "Costs".
// Only on request, so the guide screenshots don't change.
if (q.get("chan") === "5")
  channels.push({
    id: 5,
    name: "Фото меню",
    dir: `${ROOT}/Рецепти`,
    agent: "claude",
    command: "",
    position: 4,
    createdAt: 0,
    running: false,
    unread: false,
    exit: 0,
  } as (typeof channels)[number]);
// ?local=1 — a channel of the own agent (local model) with a short conversation and a pending request to change a file.
// Only on request, so the other screenshots don't change.
const LOCAL = q.get("local") === "1";
if (LOCAL)
  channels.push({
    id: 6,
    name: "Аудит безпеки",
    dir: `${ROOT}/Бот замовлень`,
    agent: "local",
    command: "",
    position: 4,
    createdAt: 0,
    running: false,
    unread: false,
    exit: null,
  } as (typeof channels)[number]);
const localConfig = {
  source: "local",
  modelDir: "~/Моделі/gemma-4-26b",
  modelFile: "",
  context: 65536,
  variant: "",
  serverPath: "",
  extra: "",
  remoteUrl: "",
  remoteModel: "",
  remoteContext: 32768,
  // ?localAllow=1: one switch on and one off, to compare the two states side by side.
  allowWrites: q.get("localAllow") === "1",
  allowCommands: false,
};
let localStatus: Record<string, unknown> = LOCAL
  ? { state: "ready", model: "gemma-4-26b-a4b-it.Q4_K_M.gguf", context: 65536 }
  : { state: "stopped" };
// ?localFresh=1 (videos): the own agent's conversation starts empty and nothing waits for an answer; the recording
// plays the turn with window.__demo.local.
const LOCAL_FRESH = q.get("localFresh") === "1";
const localHistory: Record<string, unknown>[] = [
  { role: "user", content: "Перевір, чи бот не пише токен у журнал." },
  {
    role: "assistant",
    content: "",
    tool_calls: [{ id: "c1", type: "function", function: { name: "search", arguments: '{"pattern":"TOKEN"}' } }],
  },
  {
    role: "tool",
    tool_call_id: "c1",
    content: 'bot.py:12: log.info(f"start with {TOKEN}")\nbot.py:3: TOKEN = os.environ["BOT_TOKEN"]',
  },
  {
    role: "assistant",
    content:
      "Так, `bot.py:12` пише токен у журнал під час запуску. Будь-хто з доступом до журналу отримає повний доступ до бота. Пропоную прибрати токен із повідомлення.",
    tool_calls: [
      {
        id: "c2",
        type: "function",
        function: { name: "edit_file", arguments: '{"path":"bot.py"}' },
      },
    ],
  },
];
const demoConv = (id: string, title: string, updatedAt: number, branchOf: string | null = null) => ({
  id,
  title,
  branchOf,
  updatedAt,
  count: 4,
  busyElsewhere: false,
});
const localConvs = [
  demoConv("dc1", "Перевір, чи бот не пише токен у журнал.", Date.now() - 60_000),
  demoConv("dc2", "Знайди, де бот не перевіряє розмір файлу", Date.now() - 86_400_000),
  demoConv("dc3", "Знайди, де бот не перевіряє розмір файлу", Date.now() - 90_000_000, "dc2"),
];
// ?peers=1: conversation sync with two own computers, one of them in a VPN, and a third asking to be let in;
// ?peerCode=1 also shows a join code; ?peerNotes=1 shows a removed computer and a withdrawn code.
// ?access=off|on|empty|ask|computer|ended|live|broken|starting|offline|full|taken — "Settings → Access to Flow".
const ACCESS = q.get("access") ?? "off";
const accessState = {
  on: ACCESS !== "off",
  running: !["off", "broken", "starting"].includes(ACCESS),
  error: ACCESS === "broken" ? "Address already in use" : null,
  // taken: another program holds the usual port.
  port: ACCESS === "taken" ? 50213 : 47910,
  usualPort: 47910,
  reached: !["off", "empty"].includes(ACCESS),
  addresses: ACCESS === "offline" ? [] : ["192.168.1.24:47910"],
  pairing: null as Record<string, unknown> | null,
  devices:
    ACCESS === "off" || ACCESS === "empty"
      ? []
      : [
          {
            id: 1,
            name: "Pixel 9",
            kind: "phone",
            level: "control",
            added: Date.now() - 9 * DAY,
            lastSeen: at(8, 2),
            revoked: null,
            connections: ACCESS === "live" ? 2 : 0,
          },
          {
            id: 2,
            name: "studio",
            kind: "computer",
            level: "view",
            added: Date.now() - 20 * DAY,
            lastSeen: at(19, 15) - 3 * DAY,
            revoked: null,
            connections: 0,
          },
        ],
  listFull: ACCESS === "full",
};
// The command as the core produces it for firewalld (src-tauri/src/hub/firewall.rs).
const flowRules = (verb: string, protos: string[]) =>
  [
    ...protos.flatMap((p) =>
      ["10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16", "100.64.0.0/10"].map(
        (n) =>
          `sudo firewall-cmd --permanent --${verb}-rich-rule='rule family="ipv4" source address="${n}" port port="47910" protocol="${p}" accept'`,
      ),
    ),
    "sudo firewall-cmd --reload",
  ].join(verb === "add" ? " && \\\n" : "; \\\n");
const flowFirewall = (code: boolean) => ({
  kind: "firewalld",
  allow: flowRules("add", code ? ["udp", "tcp"] : ["udp"]),
  undo: flowRules("remove", ["udp", "tcp"]),
});
const accessWindow = (patch: Record<string, unknown>) => ({
  svg: null,
  text: null,
  address: null,
  code: null,
  until: Date.now() + 581_000,
  request: null,
  ended: null,
  ...patch,
});
if (ACCESS === "ask" || ACCESS === "computer")
  accessState.pairing = accessWindow({
    request: {
      id: "r1",
      name: ACCESS === "ask" ? "Galaxy Tab" : "laptop",
      kind: ACCESS === "ask" ? "phone" : "computer",
      words: ["melon", "bridge", "owl", "paper"],
      known: ACCESS === "computer",
    },
  });
if (ACCESS === "ended") accessState.pairing = accessWindow({ ended: "tooManyAttempts" });
const accessLog = [
  { at: at(8, 5), device: 1, name: "Pixel 9", what: "message", count: 3 },
  { at: at(8, 2), device: 1, name: "Pixel 9", what: "confirmed", count: 1 },
  { at: at(8, 2), device: 1, name: "Pixel 9", what: "connected", count: 1 },
  { at: at(19, 15) - 3 * DAY, device: 2, name: "studio", what: "terminal", count: 1 },
  { at: at(19, 14) - 3 * DAY, device: 2, name: "studio", what: "refused", count: 2 },
  { at: at(12, 0) - 9 * DAY, device: 1, name: "Pixel 9", what: "paired", count: 1 },
  { at: at(11, 58) - 20 * DAY, device: null, name: "", what: "on", count: 1 },
];
const localPeers = {
  on: q.get("peers") === "1",
  discovery: true,
  addresses: ["192.168.1.24:51734", "10.8.0.3:51734"],
  key: "5b1e 90c4 77ad 2f38",
  requests:
    q.get("peers") === "1"
      ? [{ id: "k-studio", name: "studio", key: "c07d 41f2 9e6b 83a5", addr: "192.168.1.31", old: false }]
      : [],
  removed: q.get("peerNotes") === "1" ? [{ name: "old-laptop", by: "office-pc", at: Date.now() - 86_400_000 }] : [],
  removedHere: null,
  codeGuessed: q.get("peerNotes") === "1",
  outdated: false,
  peers:
    q.get("peers") === "1"
      ? [
          { id: "k-laptop", name: "laptop", addr: "", online: true, lastSync: Date.now() - 20_000 },
          {
            id: "k-office",
            name: "office-pc",
            addr: "10.8.0.7:51734",
            online: false,
            lastSync: Date.now() - 7_200_000,
          },
        ]
      : [],
  code: q.get("peerCode") === "1" ? "K7Q2M-X9DPA" : null,
};
/** The conversation the video plays (?localFresh=1): what the agent already said, for the history reload after a turn. */
const localPlayed: Record<string, unknown>[] = [];
const localAsk = {
  id: 1,
  channel: 6,
  ask: {
    type: "write",
    path: "bot.py",
    created: false,
    diff: '--- a/bot.py\n+++ b/bot.py\n@@ -10,4 +10,4 @@\n \n def main():\n-    log.info(f"start with {TOKEN}")\n+    log.info("start")\n     app.run()',
  },
};
/** Interface text in the language of the page: the helpers below find buttons by it. */
const label = (key: Key) => DICTS[(q.get("lang") ?? "uk") as keyof typeof DICTS][key] ?? key;
const E = "\x1b[";
/** The agent's input box. It draws its own cursor and hides the terminal's, like the real one. */
const agentBox =
  `${E}?25l${E}2m╭${"─".repeat(46)}╮${E}0m\r\n${E}2m│${E}0m > ${E}7m ${E}0m${" ".repeat(42)}${E}2m│${E}0m\r\n` +
  `${E}2m╰${"─".repeat(46)}╯${E}0m\r\n${E}2m  ? підказки${E}0m\r\n`;
const claudeHello = (dir: string) =>
  `${E}1;38;5;173m✻ Welcome to Claude Code!${E}0m\r\n\r\n${E}2m  cwd: ${dir}${E}0m\r\n\r\n`;
/** What a channel shows right after it starts: a shell prompt in a plain terminal, the command or the agent elsewhere. */
const startScreen = (c: { dir: string; agent: string; command: string }) => {
  if (c.agent === "claude") return claudeHello(c.dir) + agentBox;
  if (c.agent !== "custom") return `${E}1m${c.agent}${E}0m\r\n${E}2m  ${c.dir}${E}0m\r\n\r\n> `;
  if (c.command)
    return `${E}2m$ ${c.command}${E}0m\r\n\r\n> bakery@1.4.0 dev\r\n> vite\r\n\r\n  ${E}32m➜${E}0m  Local: http://localhost:5174/\r\n`;
  const prompt = `${E}1;32mdemo@bakery${E}0m:${E}1;34m~${E}0m$ `;
  return `${prompt}ls Проєкти\r\nБот замовлень  Рецепти  Сайт пекарні  Ідеї.md\r\n${prompt}`;
};
/** Attached terminal screens: the agent "types" here in the video recording (window.__demo.agentType). */
const senders: Record<number, (bytes: number[]) => void> = {};
const screens: Record<number, string> = {
  1:
    claudeHello(`${ROOT}/Сайт пекарні`) +
    `> Додай на сайт кнопку «Повторити замовлення»\r\n\r\n` +
    `${E}38;5;114m●${E}0m Читаю src/pages/Orders.tsx і src/lib/cart.ts…\r\n` +
    `${E}38;5;114m●${E}0m ${E}1mUpdate${E}0m(src/pages/Orders.tsx)\r\n  ⎿  Додано 18 рядків, прибрано 2\r\n` +
    `${E}38;5;114m●${E}0m ${E}1mBash${E}0m(npm test)\r\n  ⎿  ${E}32m✓ 86 тестів пройдено${E}0m\r\n\r\n` +
    `Готово: кнопка є біля кожного минулого замовлення.\r\nОдне натискання — і кошик повний.\r\n\r\n` +
    `${E}38;5;174m✻${E}0m Дивлюся стилі таблиці… (12s · esc to interrupt)\r\n\r\n` +
    agentBox,
  2: `${E}1mOpenAI Codex${E}0m — продовжено останню сесію\r\n\r\n> Додай відповідь про графік роботи у вихідні\r\n\r\n${E}36mthinking${E}0m Перевіряю src/replies.ts…\r\n${E}32mapplied patch${E}0m src/replies.ts (+24 −6)\r\n\r\nГотово. Бот відповідає й на запитання про свята.\r\n`,
  3: `${E}2m$ npm run dev${E}0m\r\n\r\n> bakery@1.4.0 dev\r\n> vite\r\n\r\n${E}31merror${E}0m Port 5173 is already in use\r\n`,
};
screens[5] = `${E}2m${ROOT}/Рецепти${E}0m\r\nДобірка фото для меню готова.\r\n${E}2m(агент завершив роботу)${E}0m\r\n`;
const fsTree: Record<string, { name: string; dir: boolean }[]> = {
  [ROOT]: [
    { name: "Бот замовлень", dir: true },
    { name: "Рецепти", dir: true },
    { name: "Сайт пекарні", dir: true },
    { name: "Ідеї.md", dir: false },
  ],
  [`${ROOT}/Сайт пекарні`]: [
    { name: "public", dir: true },
    { name: "src", dir: true },
    { name: "index.html", dir: false },
    { name: "package.json", dir: false },
    { name: "README.md", dir: false },
    { name: "Меню на зиму.md", dir: false },
  ],
  [`${ROOT}/Бот замовлень`]: [
    { name: "src", dir: true },
    { name: "README.md", dir: false },
  ],
  [`${ROOT}/Рецепти`]: [{ name: "Житній хліб.md", dir: false }],
};
const mdFiles: Record<string, string> = {
  [`${ROOT}/Ідеї.md`]:
    "# Ідеї\n\n- [ ] Листівка до кожного торта\n- [x] Перенести сайт на HTTPS\n\n> Обговорити у вівторок за чаєм.",
};
const ls = (dir: string) => (fsTree[dir] ?? []).map((e) => ({ ...e, path: `${dir}/${e.name}` }));

// Notes: an in-memory tree of any depth (like DbStore in the core).
type DemoNode = {
  id: string;
  parentId: string | null;
  kind: "folder" | "note";
  title: string;
  icon: string;
  favorite: boolean;
  position: number;
  createdAt: number;
  updatedAt: number;
  deletedAt: number | null;
};
const nodes: DemoNode[] = [];
const bodies: Record<string, string> = {};
const addNode = (
  id: string,
  parentId: string | null,
  kind: "folder" | "note",
  title: string,
  icon = "",
  body = "",
  favorite = false,
) => {
  nodes.push({
    id,
    parentId,
    kind,
    title,
    icon,
    favorite,
    position: nodes.filter((n) => n.parentId === parentId).length,
    createdAt: at(9, 0) - 5 * DAY,
    updatedAt: at(10, 30),
    deletedAt: null,
  });
  bodies[id] = body;
};
addNode("n1", null, "folder", "Робота", "briefcase");
addNode(
  "n2",
  "n1",
  "note",
  "Графік пекарні",
  "store",
  "## Пекарня «Рукавичка»\n\n- Графік: пн–сб, 8:00–19:00\n- Гарячий хліб — щодня о 9:00 і 16:00\n\n> Торти на замовлення — щонайменше за три дні.\n\n### Хто допомагає\n\n1. Кухня — двері з дзвіночком\n2. Питання — у чат команди",
  true,
);
addNode(
  "n3",
  "n1",
  "note",
  "Рецепт: житній хліб",
  "wheat",
  "- [x] Оживити закваску звечора\n- [ ] Замісити тісто\n- [ ] Випікати 45 хвилин\n\nДив. також [[Чому не підійшло тісто]] і [[Графік пекарні|графік]].\n\n#хліб #рецепти/щодня",
);
addNode(
  "n4",
  "n3",
  "note",
  "Чому не підійшло тісто",
  "triangle-exclamation-point",
  "- холодна кухня\n- стара закваска",
);
addNode("n5", "n1", "folder", "Меню", "cake");
addNode(
  "n6",
  "n5",
  "note",
  "Сезонні смаколики",
  "calendar-days",
  "| Що | Коли |\n|---|---|\n| Гарбузовий пиріг | до кінця листопада |\n| Імбирні пряники | до середини січня |\n\n#меню #рецепти",
);
addNode("n7", null, "folder", "Особисте", "house");
addNode(
  "n8",
  "n7",
  "note",
  "Ідеї подарунків",
  "gift",
  '---\nbanner: "[[banner.jpg]]"\nbanner_y: 0.4\n---\n- книга про сад\n- навушники\n\n![[banner.jpg]]',
);
addNode("n9", "n7", "note", "Список покупок", "shopping-cart", "- кава\n- папір А4");
addNode(
  "n10",
  null,
  "note",
  "Ідеї на наступний місяць",
  "💡",
  "Майстер-клас для дітей і хліб за передзамовленням.",
  true,
);
addNode("n11", null, "note", "Стара чернетка", "", "чернетка");
addNode("n12", null, "folder", "Шаблони", "layout-template");
addNode(
  "n13",
  "n12",
  "note",
  "Протокол наради {{date:DD.MM}}",
  "users",
  "**Дата:** {{date:DD.MM.YYYY}}, {{time}}\n\n## Присутні\n\n- \n\n## Рішення\n\n- [ ] ",
);
addNode("n14", "n12", "note", "Відкриття крамниці", "list-checks", "- [ ] Увімкнути піч\n- [ ] Розкласти хліб");
const versions: Record<string, { savedAt: number; title: string; body: string }[]> = {
  n2: [
    { savedAt: at(9, 40), title: "Графік пекарні", body: "## Пекарня «Рукавичка»\n\n- Графік: пн–сб, 8:00–19:00" },
    { savedAt: at(9, 0) - DAY, title: "Графік", body: "Пекарня «Рукавичка»" },
  ],
};
nodes.find((n) => n.id === "n11")!.deletedAt = at(9, 0) - 3 * DAY;
const tagsOf = (b: string) => [
  ...new Set(
    [...b.matchAll(/(?:^|[\s(])#([\p{L}\p{N}_\-/]+)/gmu)]
      .map((m) => m[1].toLowerCase())
      .filter((t) => !/^\d+$/.test(t)),
  ),
];
/** Text and title of a note as shown: the search, its snippets and the tags work on the translated data too. */
const shownBody = (id: string) => (EN ? toEn(bodies[id] ?? "") : (bodies[id] ?? ""));
const shownTitle = (n: (typeof nodes)[number]) => (EN ? toEn(n.title) : n.title);
const demoHit = (n: (typeof nodes)[number], q: string) => {
  // Like snippet in the core: list markers and task checkboxes are markup.
  const body = shownBody(n.id)
    .replace(/^\s*(?:[-*+]|\d+\.)\s+(?:\[[ xX]\]\s+)?/gm, "")
    .replace(/\s+/g, " ");
  const i = Math.max(0, body.toLowerCase().indexOf(q.toLowerCase()) - 40);
  const path: string[] = [];
  for (let p = n.parentId; p; p = nodeOf(p).parentId) path.unshift(nodeOf(p).title);
  return {
    id: n.id,
    kind: n.kind,
    title: n.title,
    icon: n.icon,
    snippet: (i ? "…" : "") + body.slice(i, i + 140),
    path,
  };
};
const nodeOf = (id: unknown) => nodes.find((n) => n.id === id)!;
const kidsOf = (p: string | null) =>
  nodes.filter((n) => n.parentId === p && n.deletedAt === null).sort((a, b) => a.position - b.position);
const subtree = (id: string): string[] => [id, ...nodes.filter((n) => n.parentId === id).flatMap((n) => subtree(n.id))];

// ?seq=N — custom starting number (the second "PC + phone" video page: new entry numbers don't collide).
let seq = Number(q.get("seq") ?? 100);
const task = (id: number, messageId: number, title: string, state: string, spans: [number, number | null][]) => ({
  id,
  messageId,
  title,
  day: today,
  state,
  createdAt: spans[0][0],
  doneAt: state === "done" ? spans.at(-1)![1] : null,
  intervals: spans.map(([start, end]) => ({ start, end })),
});
const tasks = [
  task(1, 2, "Зимове меню для вітрини", "done", [[at(9, 10), at(10, 25)]]),
  task(2, 3, "Святковий торт №118 у формі рукавички", LATE ? "done" : "running", [
    [at(10, 30), at(11, 5)],
    ...(LATE
      ? ([
          [at(11, 40), at(13, 5)],
          [at(14, 0), at(14, 55)],
        ] as [number, number][])
      : ([[at(11, 40), null]] as [number, null][])),
  ]),
  task(3, 5, "Вивіска до свята", "paused", [[at(11, 0), at(11, 35)]]),
  ...(LATE
    ? [
        task(4, 21, "Фотографії для сайту пекарні", "paused", [
          [at(13, 5), at(14, 0)],
          [at(15, 40), at(16, 49)],
        ]),
        task(5, 22, "Відповіді на листи", "done", [[at(17, 10), at(17, 50)]]),
      ]
    : []),
];
/** Time tracked on the day's events: their tasks are in the statistics, but not among the chat entries. */
const eventTasks = [
  task(9, 0, "Майстер-клас з пряників", LATE ? "done" : "running", [
    [at(11, 0), at(11, 25)],
    LATE ? [at(12, 8), at(13, 0)] : [Date.now() - 12 * 60_000 - 7_000, null],
  ]),
  ...(LATE ? [task(10, 0, "Дзвінок з фотографом", "done", [[at(15, 0), at(15, 35)]])] : []),
];
/** The event's timer as the core returns it. */
const timerOf = (id: number) => {
  const t = eventTasks.find((x) => x.id === id);
  if (!t) return undefined;
  return {
    taskId: t.id,
    state: t.state,
    doneMs: t.intervals.reduce((sum, i) => sum + (i.end === null ? 0 : i.end - i.start), 0),
    since: t.intervals.at(-1)!.end === null ? t.intervals.at(-1)!.start : null,
  };
};
type DemoStep = {
  id: number;
  refType: string;
  refId: number;
  parentId: number | null;
  position: number;
  title: string;
  body: string;
  createdAt: number;
  updatedAt: number;
};
const st = (
  id: number,
  ref: string,
  parentId: number | null,
  h: number,
  m: number,
  title: string,
  body = "",
): DemoStep => {
  const [refType, refId] = ref.split(":");
  return {
    id,
    refType,
    refId: Number(refId),
    parentId,
    position: id,
    title,
    body,
    createdAt: at(h, m),
    updatedAt: at(h, m),
  };
};
const steps: Record<string, DemoStep[]> = {
  "message:1": [st(1, "message:1", null, 9, 0, "Розібрати пошту", "побажання до тортів — у папку «Замовлення»")],
  "task:2": [
    st(2, "task:2", null, 10, 40, "Узгодити начинку: мак і горіхи"),
    st(3, "task:2", null, 11, 45, "Намалювати **ескіз** прикраси", "кольори — як на листівці"),
  ],
  // Subtopics: an example with items that have their own details on several levels.
  "message:8": [
    st(10, "message:8", null, 8, 35, "закінчилось борошно, замовили ще"),
    st(11, "message:8", 10, 8, 40, "була порожня велика бочка"),
    st(12, "message:8", 10, 8, 45, "план закупівлі: три мішки житнього борошна та дві пачки родзинок"),
    st(13, "message:8", 12, 8, 50, "знайшли рецепт із казки про Колобка, якого не знали"),
    st(14, "message:8", 12, 8, 51, "тепер можна спекти пиріг у формі рукавички"),
    st(15, "message:8", null, 8, 52, "пироги на прилавку"),
    st(16, "message:8", 15, 8, 53, "намалювали цінники, крамницю відчинено"),
  ],
};
// Entry steps come from its task if time was tracked on it (like store::processes::entry_ref).
const stepKey = (m: { id: number; task: { id: number } | null }) => (m.task ? `task:${m.task.id}` : `message:${m.id}`);
const msg = (id: number, h: number, m: number, body: string, extra: Partial<Record<string, unknown>> = {}) => ({
  id,
  day: today,
  createdAt: at(h, m),
  kind: "text",
  body,
  mark: "",
  eventId: null,
  attachments: [],
  task: tasks.find((t) => t.messageId === id) ?? null,
  steps: [] as unknown[],
  ...extra,
});
const messages = [
  msg(8, 8, 30, "Відкрити крамницю"),
  msg(1, 8, 55, "Почала день: пошта, **3 нові замовлення** на торти"),
  msg(2, 9, 10, "Зимове меню для вітрини\n- фото пирогів готові\n- бракує ціни на _гарбузовий пиріг_"),
  msg(3, 10, 30, "Святковий торт №118 у формі рукавички", { mark: "🔥" }),
  {
    id: 4,
    day: today,
    createdAt: at(10, 50),
    kind: "event",
    body: "",
    mark: "",
    eventId: 1,
    attachments: [],
    task: null,
    steps: [] as unknown[],
  },
  msg(5, 11, 0, "Вивіска до свята — чекаю ~~розміри~~ ескіз від дизайнерки"),
  msg(6, 11, 20, "Рецепт: [хліб на заквасці](https://example.org/bread)"),
  ...(LATE ? [msg(21, 13, 5, "Фотографії для сайту пекарні"), msg(22, 17, 10, "Відповіді на листи")] : []),
];
// ?paste=1 — a large paste: wide code, a table and a long link (checks that nothing gets clipped).
if (q.get("paste"))
  messages.push(
    msg(
      7,
      11,
      40,
      [
        "Таблиця замовлень:",
        "```",
        "2026-11-28;Кав'ярня «Приклад»;12345678901234567890;Святковий торт №118 у формі рукавички, з маком і горіхами;12 480,00;UAH;виконано",
        "2026-11-29;Пані Вигадана;12345678901234567890;Дванадцять пиріжків з капустою і ще один у подарунок;1 200,00;UAH;виконано",
        "```",
        "| Дата | Замовник | Номер | Що спекти | Сума | Валюта | Стан |",
        "|---|---|---|---|---|---|---|",
        "| 28.11 | Кав'ярня «Приклад» | 12345678901234567890 | Святковий торт №118 у формі рукавички | 12 480,00 | UAH | виконано |",
        "",
        "https://example.org/bakery/orders/2026/11/very-long-link-without-any-spaces-that-goes-on-and-on-and-on-and-on-and-on",
      ].join("\n"),
    ),
  );
// ?paste=table: an already sent table with tabs, stored as plain text; after load a table from the clipboard is
// "pasted" into the input.
const PASTE_TSV =
  "Дата\tЗамовник\tЩо спекти\tСума\n28.11\tКав'ярня «Приклад»\tСвятковий торт №118 у формі рукавички\t12 480,00\n29.11\tПані Вигадана\tДванадцять пиріжків з капустою\t1 200,00";
if (q.get("paste") === "table") messages.push(msg(9, 11, 45, PASTE_TSV));
// A step with the same wide paste, because steps have their own layout.
if (q.get("paste"))
  steps["message:7"] = [
    st(
      90,
      "message:7",
      null,
      11,
      50,
      "Замовлення тижня",
      (messages.find((m) => m.id === 7)!.body as string).split("\n").slice(1).join("\n"),
    ),
  ];
const remindersOf = (offsets: number[], startAt: number) =>
  offsets.map((o, i) => ({ id: ++seq + i, offsetMin: o, fireAt: startAt - o * 60_000, fired: false }));
const noSeries = { seriesId: null as number | null, repeat: null as string | null, repeatUntil: null as string | null };
const events = [
  {
    id: 1,
    title: "Дзвінок з фотографом",
    kind: "event",
    startAt: at(15, 0),
    day: today,
    status: LATE ? "done" : "planned",
    createdAt: at(10, 50),
    updatedAt: at(10, 50),
    ...noSeries,
    reminders: [{ id: 1, offsetMin: 15, fireAt: at(14, 45), fired: LATE }],
    comments: [] as unknown[],
    timer: timerOf(10),
  },
  {
    id: 3,
    title: "Майстер-клас з пряників",
    kind: "event",
    startAt: at(11, 0),
    day: today,
    status: LATE ? "done" : "in_progress",
    createdAt: at(8, 0),
    updatedAt: at(11, 0),
    ...noSeries,
    reminders: remindersOf([], 0),
    comments: [] as unknown[],
    timer: timerOf(9),
  },
  {
    id: 2,
    title: "Забрати квіти для зали",
    kind: "event",
    startAt: at(9, 0),
    day: today,
    status: "done",
    createdAt: at(8, 0),
    updatedAt: at(9, 5),
    ...noSeries,
    reminders: remindersOf([], 0),
    comments: [
      { id: 1, eventId: 2, body: "Вже стоять на вікні", createdAt: at(9, 5), updatedAt: at(9, 5) },
    ] as unknown[],
  },
];
// Planner: a weekly meeting (series) and a few events this month around today.
{
  const plan = (
    id: number,
    offsetDays: number,
    h: number,
    m: number,
    title: string,
    extra: Record<string, unknown> = {},
  ) => {
    const d = dayAway(offsetDays);
    events.push({
      id,
      title,
      kind: "event",
      startAt: at(h, m, d),
      day: dayKey(d),
      status: offsetDays < 0 ? "done" : "planned",
      createdAt: at(8, 0),
      updatedAt: at(8, 0),
      ...noSeries,
      reminders: [{ id: id * 10, offsetMin: 15, fireAt: at(h, m, d) - 15 * 60_000, fired: false }],
      comments: [],
      ...extra,
    });
  };
  for (let w = -16; w <= 8; w++) plan(100 + w, w * 7 + 1, 10, 0, "Планірка команди", { seriesId: 1, repeat: "weekly" });
  plan(201, 2, 11, 30, "Дегустація нових пирогів");
  plan(202, 2, 11, 45, "Замовити борошно");
  plan(203, 5, 14, 0, "Зустріч з дизайнеркою");
  plan(204, -4, 16, 0, "Прикрасити вітрину");
  plan(205, 9, 9, 0, "Графік змін на січень");
  plan(206, 2, 15, 0, "Фотозйомка меню");
  plan(207, 2, 16, 30, "Розіслати запрошення");
}
/** A recurring event, as store::series in the core: its later occurrences are events of their own, 60 days ahead. */
function repeatEvent(e: (typeof events)[number]) {
  const own = e as typeof e & { seriesId: number | null };
  if (own.seriesId !== null)
    for (let i = events.length - 1; i >= 0; i--)
      if (events[i].seriesId === own.seriesId && events[i].startAt > e.startAt) events.splice(i, 1);
  if (!e.repeat) {
    own.seriesId = null;
    return;
  }
  own.seriesId ??= ++seq;
  const first = new Date(e.startAt);
  for (let n = 1; n <= 60; n++) {
    const d = new Date(
      first.getFullYear(),
      first.getMonth(),
      first.getDate() + n,
      first.getHours(),
      first.getMinutes(),
    );
    const day = dayKey(d);
    if (e.repeatUntil && day > e.repeatUntil) break;
    const last = new Date(d.getFullYear(), d.getMonth() + 1, 0).getDate();
    const fits =
      e.repeat === "daily" ||
      (e.repeat === "weekdays" && d.getDay() !== 0 && d.getDay() !== 6) ||
      (e.repeat === "weekly" && n % 7 === 0) ||
      (e.repeat === "monthly" && d.getDate() === Math.min(first.getDate(), last));
    if (!fits) continue;
    events.push({
      ...e,
      id: ++seq,
      startAt: d.getTime(),
      day,
      status: "planned",
      reminders: remindersOf(
        e.reminders.map((x) => x.offsetMin),
        d.getTime(),
      ),
      comments: [],
      timer: undefined,
    });
  }
}
// Same as store::plain_line in the core (simplified): titles without Markdown markers.
const plain = (l: string) =>
  l
    .replace(/!?\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/<\/?u>|\*\*|__|~~|`/g, "")
    .replace(/(^|\s)[_*]|[_*](?=\s|$)/g, "$1")
    .trim();
const withSteps = <M extends { id: number; task: { id: number } | null }>(m: M) => ({
  ...m,
  steps: steps[stepKey(m)] ?? [],
});
const report = () =>
  messages
    .filter((m) => m.kind === "text")
    .map((m) => "- " + m.body.split("\n").join("\n  "))
    .join("\n");
// Like compose::tree_lines in the core: without details — all first-level items, with details — the whole tree with text.
// Expanded in the report: "m:ID" — topic, "s:ID" — sub-item. ?tree=1 — example with an expanded branch.
let savedReport: string | null = null;
let savedReportAt: number | null = null;
const reportVersions: { id: number; day: string; content: string; savedAt: number }[] = [
  { id: 1, day: today, content: "- Відкрити крамницю\n- Почала день: пошта", savedAt: at(9, 30) },
];
const reportOpen: Record<string, boolean> = q.get("tree") ? { "s:10": true, "s:12": true } : {};
const mk = (k: string, open: boolean, marks: boolean) => (marks ? `<span data-wf="${k}:${open ? 1 : 0}"></span>` : "");
// Like compose::tree_lines in the core: unchecked — as the user expanded it, checked — everything.
const treeLines = (list: DemoStep[], parent: number | null, depth: number, full: boolean, marks: boolean): string[] =>
  list
    .filter((x) => x.parentId === parent)
    .flatMap((x) => {
      const kids = list.some((y) => y.parentId === x.id);
      const pad = "  ".repeat(depth);
      const open = full || reportOpen[`s:${x.id}`] === true;
      const m = !full && (kids || x.body.trim()) ? mk(`s:${x.id}`, open, marks) : "";
      return [
        `${pad}- ${m}${x.title}`,
        ...(open
          ? [
              ...x.body
                .split("\n")
                .filter((l) => l.trim())
                .map((l) => `${pad}  ${l}`),
              ...treeLines(list, x.id, depth + 1, full, marks),
            ]
          : []),
      ];
    });
const composed = (details: boolean, marks = true) =>
  messages
    .filter((m) => m.kind === "text")
    .map((m) => {
      const list = steps[stepKey(m)] ?? [];
      const t = reportOpen[`m:${m.id}`];
      const shown = t !== false;
      const head =
        "- " + (!details && list.length ? mk(`m:${m.id}`, shown, marks) : "") + m.body.split("\n").join("\n  ");
      const sub = details || t !== false ? treeLines(list, null, 1, details, marks) : [];
      return [head, ...sub].join("\n");
    })
    .join("\n");

/** The edited report with the steps under their topics, like compose::nest_topics in the core: the saved text has none. */
const nested = (content: string, details: boolean) => {
  const lines = content.split("\n");
  for (const m of messages.filter((x) => x.kind === "text")) {
    const list = steps[stepKey(m)] ?? [];
    const head = plain(EN ? toEn(m.body.split("\n")[0]) : m.body.split("\n")[0]);
    const i = lines.findIndex((l) => l.startsWith("- ") && plain(l.slice(2).replace(/\\/g, "")).startsWith(head));
    if (i < 0 || !list.length) continue;
    const shown = details || reportOpen[`m:${m.id}`] !== false;
    let end = i + 1;
    for (let k = end; k < lines.length && (!lines[k].trim() || /^\s/.test(lines[k])); k++)
      if (lines[k].trim()) end = k + 1;
    if (shown) lines.splice(end, 0, ...treeLines(list, null, 1, details, true));
    if (!details) lines[i] = `- ${mk(`m:${m.id}`, shown, true)}${lines[i].slice(2)}`;
  }
  return lines.join("\n");
};

// Statistics: one made-up list of work per day; the totals, the charts and the day timeline are all computed from it, as
// in the core (store::stats), so they always agree. Nothing is later than now.
type DayWork = {
  id: number;
  title: string;
  channelId: number | null;
  done: boolean;
  parts: [number, number][];
  totalMs: number;
};
const PAST_TITLES = [
  "Торти на замовлення",
  "Фотографії для сайту пекарні",
  "Ранкова випічка хліба",
  "Відповіді на листи",
  "Дзвінок постачальниці борошна",
  "Зимове меню для вітрини",
];
/** The same number for the same day on every run. */
const seedOf = (day: string) => [...day].reduce((h, c) => (h * 31 + c.charCodeAt(0)) % 9973, 7);
const dateOf = (day: string) => {
  const [y, m, d] = day.split("-").map(Number);
  return new Date(y, m - 1, d);
};
const worked = (day: string) => day <= today && dateOf(day).getDay() !== 0;
const work = (
  id: number,
  title: string,
  channelId: number | null,
  done: boolean,
  raw: [number, number | null][],
): DayWork => {
  const parts = raw
    .map(([a, b]) => [a, Math.min(b ?? Date.now(), Date.now())] as [number, number])
    .filter(([a, b]) => b > a);
  return { id, title, channelId, done, parts, totalMs: parts.reduce((sum, [a, b]) => sum + b - a, 0) };
};

/** The user's tasks of a day: today — the tasks of the chat and of the events, before that — made-up ones. */
function ownWork(day: string): DayWork[] {
  if (!worked(day)) return [];
  if (day === today)
    return [...tasks, ...eventTasks].map((t) =>
      work(
        t.id,
        t.title,
        null,
        t.state === "done",
        t.intervals.map((i) => [i.start, i.end]),
      ),
    );
  const d = dateOf(day);
  const seed = seedOf(day);
  const n = d.getDay() === 6 ? 3 : 4 + (seed % 2);
  let t = at(8, 20 + (seed % 5) * 10, d);
  return Array.from({ length: n }, (_, i) => {
    const len = (50 + ((seed * (i + 3)) % 7) * 12) * 60_000;
    const start = t;
    t += len + (i === 2 ? 45 : 5) * 60_000;
    // The second task starts while the first is still running: tasks can run at once.
    if (i === 0) t -= 20 * 60_000;
    return work(i + 1, PAST_TITLES[(seed + i) % PAST_TITLES.length], null, i < n - 1, [[start, start + len]]);
  });
}

/** Agent work of a day: one or two channels, seldom a third. */
function agentWork(day: string): DayWork[] {
  if (!worked(day)) return [];
  const d = dateOf(day);
  const seed = seedOf(day);
  const t = (h: number, m: number) => at(h, m, d);
  const rows: [number, string, [number, number][]][] = [
    [
      1,
      "Сайт пекарні · Claude Code",
      [
        [t(9, 20), t(10, 50 + (seed % 4) * 10)],
        [t(13, 30), t(14 + (seed % 3), 45)],
      ],
    ],
  ];
  if (day === today || (d.getDay() !== 6 && seed % 2 === 0))
    rows.push([
      2,
      "Бот замовлень · Codex",
      [
        [t(10, 0), t(11, 20)],
        [t(14, 30), t(15, 10 + (seed % 5) * 8)],
      ],
    ]);
  if (day !== today && seed % 5 === 1) rows.push([4, "Рецепти · Gemini CLI", [[t(11, 10), t(12, 5 + (seed % 6) * 8)]]]);
  return rows.map(([id, title, parts]) => work(10 + id, title, id, false, parts)).filter((r) => r.totalMs > 0);
}

/** Length of the union of intervals: parallel tasks count once. */
const unionMs = (parts: [number, number][]) => {
  let [sum, end] = [0, 0];
  for (const [a, b] of [...parts].sort((x, y) => x[0] - y[0])) {
    sum += Math.max(0, b - Math.max(a, end));
    end = Math.max(end, b);
  }
  return sum;
};

function stats(days: string[]) {
  return days.map((day) => {
    const own = ownWork(day);
    const dayEvents = events.filter((e) => e.day === day);
    const texts = messages.filter((m) => m.kind === "text" && m.createdAt <= Date.now()).length;
    return {
      day,
      tasksCreated: own.length,
      tasksDone: own.filter((t) => t.done).length,
      messages: day === today ? texts : own.length && own.length + 1 + (seedOf(day) % 4),
      taskTimeMs: own.reduce((sum, t) => sum + t.totalMs, 0),
      workTimeMs: unionMs(own.flatMap((t) => t.parts)),
      eventsDone: dayEvents.filter((e) => e.status === "done").length,
      eventsMissed: 0,
      eventsPlanned: dayEvents.filter((e) => e.status === "planned").length,
    };
  });
}

const statsAgents = (days: string[]) =>
  days.flatMap((day) =>
    agentWork(day).map((r) => ({
      day,
      channelId: r.channelId!,
      name: r.title.split(" · ")[0],
      activeMs: r.totalMs,
      commits: 1 + ((seedOf(day) + r.id) % 4),
    })),
  );

/** Day tasks for the timeline: the user's and the agents', longest first. */
const statsDayTasks = (day: string) =>
  [...ownWork(day), ...agentWork(day)].filter((r) => r.totalMs > 0).sort((a, b) => b.totalMs - a.totalMs);

// Sync hosting from this PC in the demo (?hub=…): made-up hub name, port and addresses.
const hubParam = q.get("hub");
/** Demo of a profile copy: `?syncCopied=1`. */
const copiedDemo = { shown: q.get("syncCopied") === "1" };
const hubDemo = {
  enabled: !!hubParam,
  wasOn: false,
  name: "pc-3f9c2a1d.wf-direct",
  port: 41837,
  portManual: false,
  manual: hubParam === "noaddr" ? ([] as string[]) : ["tunnel.sync.example"],
  portChanged: hubParam === "port" ? ({ from: 41205, to: 41837 } as { from: number; to: number } | null) : null,
  // Updates for phones: the demo hosting already has a made-up APK published.
  app: { version: VERSION, versionCode: MAJOR * 1e6 + MINOR * 1000 + PATCH, size: 22_700_000 } as {
    version: string;
    versionCode: number;
    size: number;
  } | null,
};
function hubStatus() {
  if (!hubDemo.enabled)
    return {
      mode: q.get("sync") === "off" || hubDemo.wasOn ? "off" : "server",
      enabled: false,
      running: false,
      name: null,
      port: null,
      portManual: false,
      addresses: [],
      manualAddresses: [],
      fingerprint: null,
      portChanged: null,
      error: null,
      app: null,
    };
  const lan = hubParam === "noaddr" ? [] : ["office-pc.sync.example"];
  return {
    mode: "hub",
    enabled: true,
    running: hubParam !== "error",
    name: hubDemo.name,
    port: hubDemo.port,
    portManual: hubDemo.portManual,
    addresses: hubParam === "error" ? [] : [...hubDemo.manual, ...lan].map((ip) => `${ip}:${hubDemo.port}`),
    manualAddresses: hubDemo.manual,
    fingerprint: "4F9A 21C7 0BE3 58D2",
    portChanged: hubDemo.portChanged,
    error:
      hubParam === "error"
        ? `Порт ${hubDemo.port} зайнятий іншою програмою. Оберіть інший порт або звільніть цей.`
        : null,
    app: hubDemo.app,
  };
}

const demoFiles = new Map<string, string>();
const demoAtts = new Map<string, unknown>();
const REMOTE = q.get("remote");
if (REMOTE) settings.remoteOpen = { computer: q.get("rpc") ?? "laptop", channels: { laptop: q.get("rch") ?? "api" } };

const handlers: Record<string, (a: Record<string, unknown>) => unknown> = {
  ...demoRemote(REMOTE, !EN),
  app_info: () => ({ version: VERSION, dataDir: "~/.local/share/org.workflowice.Workflowice", portable: false }),
  app_settings_get: () => ({ uiLang: settings.lang, closeToTray: true, theme: q.get("theme") ?? "light" }),
  app_settings_set: (a) => a.settings,
  list_fonts: () => ["Inter", "Noto Sans", "Ubuntu", "DejaVu Sans"],
  profiles_list: () =>
    q.get("problem") === "missing"
      ? {
          profiles: [],
          lastProfile: null,
          unlocked: null,
          problem: { kind: "missing", path: "/media/usb-disk/Workflowice" },
        }
      : q.get("problem") === "busy"
        ? {
            profiles: [],
            lastProfile: null,
            unlocked: null,
            problem: { kind: "busy", path: "/media/usb-disk/Workflowice", host: "office-pc", since: at(8, 40) },
          }
        : q.get("problem") === "older"
          ? {
              profiles: [],
              lastProfile: null,
              unlocked: null,
              problem: {
                kind: "older",
                path: "~/.local/share/org.workflowice.Workflowice",
                ours: VERSION,
                newest: NEXT_VERSION,
                host: "laptop",
              },
            }
          : {
              profiles: [me, { ...me, id: "p2", login: "test", name: "Тестовий профіль", color: "#2e9e6b" }],
              lastProfile: "p1",
              unlocked: q.get("locked") ? null : "p1",
            },
  data_info: () => ({
    dir: "~/.local/share/org.workflowice.Workflowice",
    portable: false,
    changeable: true,
    custom: false,
  }),
  data_inspect_dir: (a) => ({ target: `${a.path}/Workflowice`, hasData: false, profiles: [] }),
  data_export: () => 2,
  data_import_inspect: () => [
    {
      id: "p1",
      login: "demo",
      name: "Демо Користувач",
      color: "#5b5ff0",
      importedChange: at(11, 50),
      localChange: at(9, 15),
    },
    { id: "p3", login: "work", name: "Робочий", color: "#0e9384", importedChange: at(10, 0), localChange: null },
  ],
  profile_unlock: () => me,
  profile_resume: () => null,
  flow_search_warm: () => null,
  flow_search: (a) => {
    const q = String(a.query).toLowerCase();
    const hits = [
      {
        file: "/demo/s2.jsonl",
        project: "~/Проєкти/Сайт пекарні",
        started: "2026-12-02T08:10:00Z",
        at: "2026-12-02T09:42:00Z",
        person: true,
        turn: 2,
        snippet: "Додай у замовлення вибір часу: коли зручно забрати торт",
      },
      {
        file: "/demo/s2.jsonl",
        project: "~/Проєкти/Сайт пекарні",
        started: "2026-12-02T08:10:00Z",
        at: "2026-12-02T09:50:00Z",
        person: false,
        turn: 3,
        snippet: "Готово: у формі замовлення тепер можна обрати день і годину.",
      },
      {
        file: "/demo/s1.jsonl",
        project: "~/Проєкти/Бот замовлень",
        started: "2026-11-28T12:00:00Z",
        at: "2026-11-28T12:20:00Z",
        person: true,
        turn: 0,
        snippet: "…нехай бот перепитує, якщо замовлення без адреси",
      },
    ];
    // The match is highlighted in the text as shown: the English data has it elsewhere.
    const word = EN ? "order" : "замовлення";
    return q.length < 2
      ? []
      : hits.map((h) => {
          const snippet = EN ? toEn(h.snippet) : h.snippet;
          return { ...h, snippet, mark: [Math.max(0, snippet.toLowerCase().indexOf(word)), word.length] };
        });
  },
  flow_conversation: () => ({
    file: "/demo/s2.jsonl",
    project: "~/Проєкти/Сайт пекарні",
    started: "2026-12-02T08:10:00Z",
    turns: [
      {
        person: true,
        at: "2026-12-02T08:10:00Z",
        text: "Прочитай README.md і зроби сторінку з тортами.",
        actions: [],
      },
      {
        person: false,
        at: "2026-12-02T08:12:00Z",
        text: "Сторінка готова: дванадцять тортів з фото й цінами.",
        actions: ["Read: README.md", "Bash: `npm test`"],
      },
      {
        person: true,
        at: "2026-12-02T09:42:00Z",
        text: "Додай у замовлення вибір часу: коли зручно забрати торт",
        actions: [],
      },
      {
        person: false,
        at: "2026-12-02T09:50:00Z",
        text: "Готово: у формі замовлення тепер можна обрати день і годину.",
        actions: ["Edit: src/pages/Orders.tsx"],
      },
    ],
  }),
  flow_diff: () => ({
    base: "3f9c2a1d0b",
    commits: 1,
    truncated: false,
    files: [
      { path: "src/cart.ts", added: 12, removed: 3, untracked: false },
      { path: "docs/замовлення.md", added: null, removed: null, untracked: true },
    ],
    patch:
      "diff --git a/src/cart.ts b/src/cart.ts\nindex 1..2 100644\n--- a/src/cart.ts\n+++ b/src/cart.ts\n@@ -10,6 +10,15 @@ export function total(rows: Row[]) {\n   const sum = rows.reduce((s, r) => s + r.amount, 0);\n-  return sum;\n+  // Округлення до копійок — як у чеку.\n+  return Math.round(sum * 100) / 100;\n }\n",
  }),
  // The channel's chat (made up): what the agent's session file would show.
  flow_feed: (a) => {
    const now = Date.now();
    const m = 60_000;
    const items =
      a.id === 1
        ? [
            {
              kind: "person",
              text: "Додай на сайт сторінку з цінами на торти, як у меню на вітрині.",
              at: now - 9 * m,
              images: [],
            },
            { kind: "thinking", text: "Спершу подивлюся, як зроблені інші сторінки сайту." },
            { kind: "agent", text: "Подивлюся, як зроблені інші сторінки.", at: now - 9 * m },
            {
              kind: "action",
              id: "a1",
              tool: "read",
              name: "Read",
              detail: "src/pages/menu.html",
              output: '<main class="menu">…</main>',
              diff: null,
              failed: false,
              at: now - 9 * m,
            },
            {
              kind: "action",
              id: "a2",
              tool: "search",
              name: "Grep",
              detail: 'class="price"',
              output: "src/pages/menu.html:14\nsrc/styles/menu.css:3",
              diff: null,
              failed: false,
              at: now - 8 * m,
            },
            {
              kind: "action",
              id: "a3",
              tool: "write",
              name: "Write",
              detail: "src/pages/prices.html",
              output: "File created.",
              diff: '--- \n+++ \n@@ -0,0 +1,6 @@\n+<main class="menu">\n+  <h1>Ціни на торти</h1>\n+  <ul class="price">\n+    <li>Медовик — 620 ₴/кг</li>\n+    <li>Наполеон — 580 ₴/кг</li>\n+  </ul>',
              failed: false,
              at: now - 7 * m,
            },
            {
              kind: "action",
              id: "a4",
              tool: "edit",
              name: "Edit",
              detail: "src/nav.html",
              output: "The file has been updated.",
              diff: '@@ -3,3 +3,4 @@\n   <a href="/menu">Меню</a>\n+  <a href="/prices">Ціни</a>\n   <a href="/contacts">Контакти</a>',
              failed: false,
              at: now - 6 * m,
            },
            {
              kind: "action",
              id: "a5",
              tool: "run",
              name: "Bash",
              detail: "npm run build",
              output: "✓ built in 1.4s",
              diff: null,
              failed: false,
              at: now - 5 * m,
            },
            {
              kind: "agent",
              text: "Готово: сторінка **«Ціни»** є в меню сайту.\n\n- `src/pages/prices.html` — нова сторінка, у тому ж стилі, що й меню;\n- `src/nav.html` — посилання «Ціни».\n\nЦіни взяв із меню на вітрині. Перевірте, будь ласка, гарбузовий пиріг — його ціни там немає.",
              at: now - 5 * m,
            },
            {
              kind: "person",
              text: "Чудово. Зроби ще, щоб на телефоні таблиця не вилазила за край.",
              at: now - 2 * m,
              images: [],
            },
            {
              kind: "action",
              id: "a6",
              tool: "read",
              name: "Read",
              detail: "src/styles/menu.css",
              output: null,
              diff: null,
              failed: false,
              at: now - m,
            },
          ]
        : a.id === 2
          ? [
              { kind: "person", text: "Перевір, чи бот не пише токен у журнал.", at: now - 4 * m, images: [] },
              {
                kind: "action",
                id: "b1",
                tool: "search",
                name: "shell",
                detail: "rg -n token bot.py",
                output: '12:    log.info(f"start with {TOKEN}")',
                diff: null,
                failed: false,
                at: now - 3 * m,
              },
              {
                kind: "agent",
                text: "Так, `bot.py:12` пише токен у журнал під час запуску. Пропоную прибрати токен із повідомлення.",
                at: now - 3 * m,
              },
            ]
          : [];
    const have = Number(a.have ?? 0);
    const same = a.stamp === "demo" && have === items.length;
    return {
      supported: true,
      session: `demo-${a.id}`,
      stamp: "demo",
      total: items.length,
      start: 0,
      items: same ? null : items,
    };
  },
  // Sessions of the channel's agent (made up): the channel menu's "Resume a session…" list.
  flow_sessions: () => {
    const h = 3600_000;
    const now = Date.now();
    return {
      supported: true,
      sessions: [
        {
          id: "5f0c2a91-demo-0001",
          title: "Додай на сайт пекарні сторінку з цінами",
          started: now - 2 * h,
          updated: now - 20 * 60_000,
          bytes: 412_000,
        },
        {
          id: "5f0c2a91-demo-0002",
          title: "Кнопка «Замовити» не працює на телефоні",
          started: now - 26 * h,
          updated: now - 24 * h,
          bytes: 1_840_000,
        },
        {
          id: "5f0c2a91-demo-0003",
          title: "Зроби анімацію як на відео",
          started: now - 50 * h,
          updated: now - 49 * h,
          bytes: 96_000,
        },
        {
          id: "5f0c2a91-demo-0004",
          title: "Розбери таблицю замовлень за грудень",
          started: now - 98 * h,
          updated: now - 97 * h,
          bytes: 2_310_000,
        },
      ],
      contextTokens: 18_000,
    };
  },
  flow_usage: (a) => {
    // Costs of the website channel: on the days it worked, the more the longer.
    const out: object[] = [];
    for (let n = 0; n < Number(a.days ?? 30); n++) {
      const day = dayKey(new Date(now.getFullYear(), now.getMonth(), now.getDate() - n));
      const ms = agentWork(day).find((r) => r.channelId === 1)?.totalMs;
      if (n && !ms) continue;
      const k = n ? ms! / (4 * 3_600_000) : 1;
      out.push(
        {
          day,
          model: "claude-opus-5-5",
          requests: Math.round(40 * k),
          input: Math.round(900 * k),
          output: Math.round(61_000 * k),
          cacheWrite5m: 0,
          cacheWrite1h: Math.round(210_000 * k),
          cacheRead: Math.round(4_100_000 * k),
        },
        {
          day,
          model: "claude-haiku-5-5",
          requests: 6,
          input: 3000,
          output: 2000,
          cacheWrite5m: 12000,
          cacheWrite1h: 0,
          cacheRead: 40000,
        },
      );
    }
    return out;
  },
  profile_storage_dir: () => "~/.local/share/org.workflowice.Workflowice/profiles/p1",
  // Sync: ?sync=off means not connected yet; otherwise connected to the made-up sync.example. ?syncSource=pc: connected
  // to another PC that hosts; ?syncState=offline: it is unavailable. ?hub=1: this PC hosts itself; ?hub=port: the port
  // changed by itself; ?hub=error: port is busy; ?hub=noaddr: no network addresses found. Enabling and disabling work
  // in the demo (in-memory state). ?syncCopied=1: the profile turned out to be a copy from another installation and was
  // disconnected; "Got it" clears it.
  sync_copied_dismiss: () => {
    copiedDemo.shown = false;
  },
  sync_status: () =>
    copiedDemo.shown
      ? {
          connected: false,
          server: null,
          addresses: [],
          device: null,
          pending: 0,
          state: "off",
          message: null,
          lastOk: null,
          filesLeft: 0,
          source: null,
          copied: true,
        }
      : hubDemo.enabled
        ? {
            connected: true,
            server: hubDemo.name,
            addresses: [`127.0.0.1:${hubDemo.port}`],
            device: "Робочий ПК",
            pending: 0,
            state: "ok",
            message: null,
            lastOk: Date.now() - 20_000,
            filesLeft: 0,
            source: "hub",
          }
        : q.get("sync") === "off" || hubDemo.wasOn
          ? {
              connected: false,
              server: null,
              addresses: [],
              device: null,
              pending: 0,
              state: "off",
              message: null,
              lastOk: null,
              filesLeft: 0,
              source: null,
            }
          : q.get("syncSource") === "pc"
            ? {
                connected: true,
                server: "pc-3f9c2a1d.wf-direct",
                addresses: ["office-pc.sync.example:41837", "tunnel.sync.example:41837"],
                device: "Телефон",
                pending: q.get("syncState") === "offline" ? 2 : 0,
                state: q.get("syncState") ?? "ok",
                message: null,
                lastOk: Date.now() - 50 * 60_000,
                filesLeft: 0,
                source: "pc",
              }
            : {
                connected: true,
                server: "sync.example",
                addresses: ["home.sync.example:8443", "tunnel.sync.example:8443"],
                device: "Робочий ПК",
                pending: 0,
                state: "ok",
                message: null,
                lastOk: Date.now() - 40_000,
                filesLeft: 0,
                source: null,
                // ?direct=off|waiting|direct|relay|unsupported — the direct connection switch and its line.
                direct: { state: q.get("direct") ?? "off", relay: q.get("direct") === "unsupported" ? null : "public" },
              },
  // "Why unavailable?": home address — the PC does not accept connections, tunnel — not responding.
  sync_diagnose: () => [
    { addr: "office-pc.sync.example:41837", result: { kind: "refused" } },
    { addr: "tunnel.sync.example:41837", result: { kind: "timeout" } },
  ],
  sync_rescan: () => "addresses",
  sync_direct_set: () => null,
  // App update on the PC: ?upd=1 — the server offers a newer version; ?upd=portable — portable build.
  desktop_update_check: () =>
    q.get("upd") ? { version: NEXT_VERSION, installable: q.get("upd") !== "portable" } : null,
  app_update_check: () => null,
  hub_status: () => hubStatus(),
  ui_error: () => undefined,
  hub_enable: (a) => {
    Object.assign(hubDemo, { enabled: true, wasOn: false });
    if (typeof a.port === "number") Object.assign(hubDemo, { port: a.port, manual: true });
    return hubStatus();
  },
  hub_disable: () => {
    Object.assign(hubDemo, { enabled: false, wasOn: true });
    return hubStatus();
  },
  hub_reissue: () => {
    hubDemo.name = "pc-7be41c09.wf-direct";
    return hubStatus();
  },
  hub_set_addresses: (a) => {
    hubDemo.manual = (a.addresses as string[]).map((x) => x.split(":")[0]);
    return hubStatus();
  },
  hub_set_port: (a) => {
    if (typeof a.port === "number") hubDemo.port = a.port;
    hubDemo.portManual = typeof a.port === "number";
    return hubStatus();
  },
  hub_app_remove: () => {
    hubDemo.app = null;
    return hubStatus();
  },
  hub_pair: () => {
    hubDemo.portChanged = null;
    return { text: "wfsync1p:demo", svg: demoQr() };
  },
  // Commands as the core produces them for ufw (src-tauri/src/hub/firewall.rs); the demo only displays them.
  hub_firewall: () => ({
    port: hubDemo.port,
    kind: "ufw",
    allow: ["10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16", "100.64.0.0/10"]
      .map((n) => `sudo ufw allow from ${n} to any port ${hubDemo.port} proto tcp comment 'Workflowice sync'`)
      .join(" && \\\n"),
    undo: ["10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16", "100.64.0.0/10"]
      .map((n) => `sudo ufw delete allow from ${n} to any port ${hubDemo.port} proto tcp comment 'Workflowice sync'`)
      .join("; \\\n"),
  }),
  sync_default_name: () => "Робочий ПК",
  // The connected PC is unavailable — no device list (as in the core: the PC itself provides it).
  sync_devices: () =>
    q.get("syncState") === "offline"
      ? Promise.reject(new Error("offline"))
      : {
          me: "d1",
          devices: [
            {
              id: "d1",
              name: "Робочий ПК",
              createdAt: Date.now() - 9 * 86_400_000,
              seenAt: Date.now() - 40_000,
              revoked: false,
            },
            {
              id: "d2",
              name: "Телефон",
              createdAt: Date.now() - 8 * 86_400_000,
              seenAt: Date.now() - 12 * 60_000,
              revoked: false,
            },
            {
              id: "d3",
              name: "Ноутбук",
              createdAt: Date.now() - 3 * 86_400_000,
              seenAt: Date.now() - 26 * 3_600_000,
              revoked: false,
            },
          ],
        },
  sync_pair: () => ({ text: "wfsync1p:demo", svg: demoQr() }),
  sync_now: () => undefined,
  settings_get: () => settings,
  // Reminder window: demo.html?x=1#/reminder/reminder-long-5-1 — "task is running long".
  // A label with "long" — "task is running long"; any other — a reminder for the photographer call event (video recording).
  reminder_payload: (a) =>
    !String(a.label ?? "long").includes("long")
      ? {
          reminder: {
            reminderId: 1,
            eventId: 1,
            title: events[0].title,
            kind: "event",
            startAt: events[0].startAt,
            offsetMin: 15,
            noteId: null,
          },
          day: today,
          sound: "none",
          volume: 0,
          lang: settings.lang,
          appearance: settings.appearance,
        }
      : {
          long: {
            id: 5,
            title: "Фотографії для сайту пекарні",
            day: today,
            totalMs: 2 * 3_600_000 + 4 * 60_000,
            times: 1,
          },
          day: today,
          sound: "none",
          volume: 0,
          lang: settings.lang,
          appearance: settings.appearance,
        },
  reminder_close: () => undefined,
  reminder_open: () => undefined,
  settings_set: (a) => {
    settings[a.key as string] = a.value;
  },
  // Saved profile photo (crop dialog) — in page memory, shown via blob:.
  attachment_put: (a) => {
    // ?toast=long: saving the photo fails with a long error — checks that the notification wraps, stays within the
    // screen and on phones does not cover the dialog buttons and sections.
    if (q.get("toast")) realWork.stage = "put";
    if (q.get("toast"))
      throw new Error(
        `Не вдалося зберегти файл: /storage/emulated/0/Android/data/org.example.demo/files/profiles/${"x".repeat(60)}/avatar.jpg (os error 13: permission denied)`,
      );
    const id = `demo-file-${demoFiles.size + 1}`;
    demoFiles.set(id, URL.createObjectURL(new Blob([a as unknown as Uint8Array<ArrayBuffer>], { type: "image/jpeg" })));
    // Video recording: a photo for the chat entry (a made-up picture from e2e/media), not an avatar.
    const att = REC
      ? {
          id,
          messageId: null,
          day: today,
          name: "фото-торта.jpg",
          mime: "image/jpeg",
          size: 48_000,
          kind: "image",
          url: null,
          createdAt: Date.now(),
        }
      : {
          id,
          messageId: null,
          day: today,
          name: "avatar",
          mime: "image/jpeg",
          size: 0,
          kind: "avatar",
          url: null,
          createdAt: Date.now(),
        };
    demoAtts.set(id, att);
    return att;
  },
  messages_day: (a) => (a.day === today ? messages.map(withSteps) : []),
  chat_processes: () => messages.filter((m) => m.kind === "text").map(withSteps),
  chat_step: (a) => {
    const key = `${a.refType}:${a.refId}`;
    const [title, ...rest] = String(a.text).trim().split("\n");
    (steps[key] ??= []).push({
      id: ++seq,
      refType: String(a.refType),
      refId: Number(a.refId),
      parentId: (a.parentId as number | null) ?? null,
      position: seq,
      title,
      body: rest.join("\n"),
      createdAt: Date.now(),
      updatedAt: Date.now(),
    });
    return steps[key];
  },
  message_rename: (a) => {
    const m = messages.find((x) => x.id === a.id)!;
    m.body = [a.title, ...m.body.split("\n").slice(1)].join("\n");
    return withSteps(m);
  },
  message_mark: (a) => {
    const m = messages.find((x) => x.id === a.id)! as { mark?: string };
    m.mark = String(a.mark);
    return withSteps(m as never);
  },
  message_send: (a) => {
    const t = new Date();
    const m = msg(++seq, t.getHours(), t.getMinutes(), String(a.body), {
      attachments: ((a.attachmentIds as string[]) ?? []).map((id) => demoAtts.get(id)).filter(Boolean),
    });
    messages.push(m);
    return m;
  },
  tasks_active: () => tasks.filter((t) => t.state !== "done"),
  task_start_for_message: (a) => {
    const id = Number(a.messageId);
    const m = messages.find((x) => x.id === id)!;
    let t = tasks.find((x) => x.messageId === id);
    if (!t) {
      t = task(++seq, id, plain(m.body.split("\n")[0]), "running", [[Date.now(), null]]);
      tasks.push(t);
      m.task = t;
      if (steps[`message:${id}`]) {
        steps[`task:${t.id}`] = steps[`message:${id}`];
        delete steps[`message:${id}`];
      }
    } else if (t.state !== "running") {
      t.state = "running";
      t.intervals.push({ start: Date.now(), end: null });
    }
    return t;
  },
  task_action: (a) => {
    const t = tasks.find((x) => x.id === a.id)!;
    const open = t.intervals.at(-1);
    if (a.action === "resume") {
      t.state = "running";
      t.intervals.push({ start: Date.now(), end: null });
    } else {
      if (open && open.end === null) open.end = Date.now();
      t.state = a.action === "finish" ? "done" : "paused";
    }
    return t;
  },
  attachments_day: () => [
    {
      id: "a1",
      messageId: 6,
      day: today,
      name: "рецепт-хліба.pdf",
      mime: "application/pdf",
      size: 184_320,
      kind: "file",
      url: null,
      createdAt: at(9, 20),
    },
  ],
  report_get: () => ({ day: today, content: savedReport ?? report(), updatedAt: savedReportAt ?? at(11, 20) }),
  // Report editing (video recording): the saved version is shown instead of the generated one, previous ones in the change history.
  report_save: (a) => {
    reportVersions.unshift({ id: ++seq, day: today, content: savedReport ?? report(), savedAt: Date.now() - 60_000 });
    savedReport = String(a.content);
    savedReportAt = Date.now();
    return { day: today, content: savedReport, updatedAt: Date.now() };
  },
  report_restore: (a) => {
    const v = reportVersions.find((x) => x.id === a.versionId);
    if (v) savedReport = v.content;
    return { day: today, content: savedReport, updatedAt: Date.now() };
  },
  report_clipboard: (a) => composed(a.details === true, false),
  report_toggle: (a) => {
    reportOpen[`${a.kind === "message" ? "m" : "s"}:${a.id}`] = a.open === true;
    return null;
  },
  report_open_all: (a) => {
    for (const m of messages.filter((x) => x.kind === "text")) {
      reportOpen[`m:${m.id}`] = a.open === true;
      for (const s of steps[stepKey(m)] ?? []) reportOpen[`s:${s.id}`] = a.open === true;
    }
    return null;
  },
  report_compose: (a) =>
    (savedReport !== null ? nested(savedReport, a.details === true) : composed(a.details === true)) +
    (a.details ? "\n\n## Деталі\n\n### Задачі\n\n- **Зимове меню для вітрини** — 1 год 15 хв, завершено" : ""),
  report_versions: () => reportVersions,
  calendar_marks: () => ({
    reportDays: Array.from({ length: 120 }, (_, n) =>
      dayKey(new Date(now.getFullYear(), now.getMonth(), now.getDate() - n)),
    ).filter(worked),
    eventDays: [...new Set(events.map((e) => e.day))],
  }),
  events_range: (a) => events.filter((e) => e.day >= (a.from as string) && e.day <= (a.to as string)),
  event_update: (a) => {
    const e = events.find((x) => x.id === a.id)!;
    Object.assign(e, { title: a.title, startAt: a.startAt, day: dayKey(new Date(a.startAt as number)) });
    if (Array.isArray(a.offsets)) e.reminders = remindersOf(a.offsets as number[], a.startAt as number);
    if (a.repeat !== undefined) Object.assign(e, { repeat: a.repeat, repeatUntil: a.until ?? null });
    if (a.repeat !== undefined) repeatEvent(e);
    return e;
  },
  event_create: (a) => {
    const startAt = a.startAt as number;
    const e = {
      id: ++seq,
      title: String(a.title),
      kind: "event",
      startAt,
      day: dayKey(new Date(startAt)),
      status: "planned",
      createdAt: Date.now(),
      updatedAt: Date.now(),
      ...noSeries,
      repeat: (a.repeat as string | null) ?? null,
      reminders: remindersOf((a.offsets as number[]) ?? [], startAt),
      comments: [] as unknown[],
    };
    events.push(e);
    repeatEvent(e);
    return e;
  },
  // "Start working" (video recording): the event gets a timer, its entry appears in chat and a timer above the feed.
  event_set_status: (a) => {
    const e = events.find((x) => x.id === a.id)! as (typeof events)[number] & { timer?: unknown };
    e.status = String(a.status);
    let t = tasks.find((x) => (x as { eventId?: number }).eventId === e.id);
    if (a.status === "in_progress") {
      if (!t) {
        t = Object.assign(task(++seq, null as unknown as number, e.title, "running", [[Date.now(), null]]), {
          eventId: e.id,
        });
        tasks.push(t);
      } else if (t.state !== "running") {
        t.state = "running";
        t.intervals.push({ start: Date.now(), end: null });
      }
      if (!messages.some((m) => m.eventId === e.id))
        messages.push({
          id: ++seq,
          day: today,
          createdAt: Date.now(),
          kind: "event",
          body: "",
          mark: "",
          eventId: e.id,
          attachments: [],
          task: null,
          steps: [] as unknown[],
        });
    } else if (t) {
      const open = t.intervals.at(-1);
      if (open && open.end === null) open.end = Date.now();
      t.state = a.status === "done" ? "done" : "paused";
    }
    if (t)
      e.timer = {
        taskId: t.id,
        state: t.state,
        doneMs:
          t.intervals.reduce((s, i) => s + ((i.end ?? Date.now()) - i.start), 0) -
          (t.state === "running" ? Date.now() - t.intervals.at(-1)!.start : 0),
        since: t.state === "running" ? t.intervals.at(-1)!.start : null,
      };
    return e;
  },
  event_delete: (a) => {
    events.splice(
      events.findIndex((x) => x.id === a.id),
      1,
    );
  },
  event_get: (a) => events.find((e) => e.id === a.id),
  // Like store::processes::items in the core: only the days asked for, newest first.
  process_cancel: (a) => {
    const t = a.refType === "task" ? tasks.find((x) => x.id === a.refId) : undefined;
    const m = messages.find((x) => x.id === (t ? t.messageId : a.refId));
    if (m) m.cancelled = Boolean(a.on);
    const task = t ?? m?.task;
    if (task) task.state = a.on ? "done" : "paused";
  },
  process_items: (a) => {
    const list = [
      ...tasks.map((t) => ({
        refType: "task",
        refId: t.id,
        title: t.title,
        day: t.day,
        state: t.state,
        steps: steps[`task:${t.id}`]?.length ?? 0,
        messageId: t.messageId,
        mark: messages.find((m) => m.id === t.messageId)?.mark ?? "",
        cancelled: messages.find((m) => m.id === t.messageId)?.cancelled,
        at: t.createdAt,
      })),
      ...events.map((e) => ({
        refType: "event",
        refId: e.id,
        title: e.title,
        day: e.day,
        state: e.status,
        steps: 0,
        messageId: null,
        mark: "",
        at: e.startAt,
      })),
      ...messages
        .filter((m) => m.kind === "text" && !m.task)
        .map((m) => ({
          refType: "message",
          refId: m.id,
          title: plain(m.body.split("\n")[0]),
          day: m.day,
          state: "note",
          steps: steps[`message:${m.id}`]?.length ?? 0,
          messageId: m.id,
          mark: m.mark,
          cancelled: m.cancelled,
          at: m.createdAt,
        })),
    ];
    return list
      .filter((x) => x.day >= String(a.from) && x.day <= String(a.to))
      .sort((x, y) => y.day.localeCompare(x.day) || y.at - x.at)
      .map((x) => ({ ...x, at: undefined }));
  },
  process_steps: (a) => steps[`${a.refType}:${a.refId}`] ?? [],
  // Work not finished the day before: ?overnight=1 — two tasks with timers running since yesterday.
  tasks_overnight: () =>
    q.get("overnight")
      ? {
          tasks: [
            {
              id: 2,
              title: "Святковий торт №118 у формі рукавички",
              day: dayKey(dayAway(-1)),
              since: at(9, 30, dayAway(-1)),
            },
            { id: 3, title: "Вивіска до свята", day: dayKey(dayAway(-1)), since: at(17, 40, dayAway(-1)) },
          ],
          suggested: at(18, 25, dayAway(-1)),
        }
      : { tasks: [], suggested: 0 },
  tasks_overnight_resolve: () => null,
  app_quit_cancel: () => null,
  process_step_descendants: (a) => {
    const all = Object.values(steps).flat();
    const down = (id: number): number => all.filter((x) => x.parentId === id).reduce((n, x) => n + 1 + down(x.id), 0);
    return down(Number(a.id));
  },
  stats_days: (a) => stats(a.days as string[]),
  stats_agents: (a) => statsAgents(a.days as string[]),
  stats_day_tasks: (a) => statsDayTasks(a.day as string),
  show_main: () => undefined,
  // A copy, as from the real core: otherwise the UI gets the same array and misses new entries.
  notes_list: () => ({ nodes: nodes.map((n) => ({ ...n })), storage: { mode: "db" } }),
  note_get: (a) => ({ ...nodeOf(a.id), body: bodies[a.id as string] ?? "" }),
  note_create: (a) => {
    const id = `n${++seq}`;
    addNode(id, (a.parent as string) ?? null, a.kind as "note", String(a.title), "", String(a.body ?? ""));
    return nodeOf(id);
  },
  note_save: (a) => {
    const n = nodeOf(a.id);
    n.title = String(a.title).trim() || "Без назви";
    bodies[n.id] = String(a.body);
    n.updatedAt = Date.now();
    return n;
  },
  note_icon: (a) => Object.assign(nodeOf(a.id), { icon: a.icon }),
  note_favorite: (a) => Object.assign(nodeOf(a.id), { favorite: a.favorite }),
  note_move: (a) => {
    const n = nodeOf(a.id);
    n.parentId = (a.parent as string) ?? null;
    const list = kidsOf(n.parentId).filter((x) => x.id !== n.id);
    list.splice(Number(a.index), 0, n);
    list.forEach((x, i) => {
      x.position = i;
    });
  },
  note_duplicate: (a) => {
    const s = nodeOf(a.id);
    const id = `n${++seq}`;
    addNode(id, s.parentId, s.kind, `${s.title} (копія)`, s.icon, bodies[s.id]);
    return nodeOf(id);
  },
  note_trash: (a) => {
    const t = Date.now();
    for (const id of subtree(String(a.id))) {
      const n = nodeOf(id);
      if (n.deletedAt === null) n.deletedAt = t;
    }
  },
  note_restore: (a) => {
    const at0 = nodeOf(a.id).deletedAt;
    for (const id of subtree(String(a.id))) {
      const n = nodeOf(id);
      if (n.deletedAt === at0) n.deletedAt = null;
    }
  },
  note_purge: (a) => {
    for (const id of subtree(String(a.id)))
      nodes.splice(
        nodes.findIndex((n) => n.id === id),
        1,
      );
  },
  note_media_put: (a) =>
    String(a.name ?? "").match(/\.(png|jpe?g|gif|webp|mp3|mp4)$/i)
      ? `![[${a.name ?? "файл"}]]`
      : `[[${a.name ?? "файл"}]]`,
  note_file_open: () => undefined,
  notes_inbox_take: () => 0,
  notes_inbox_open: () => null,
  notes_export: () => `~/Документи/Workflowice — нотатки ${today}`,
  notes_import: () => 0,
  note_versions: (a) => versions[a.id as string] ?? [],
  note_version_restore: (a) => {
    const v = (versions[a.id as string] ?? []).find((x) => x.savedAt === a.savedAt)!;
    const n = nodeOf(a.id);
    n.title = v.title;
    bodies[n.id] = v.body;
    return n;
  },
  note_relink: (a) => {
    const me = nodeOf(a.id);
    let k = 0;
    for (const n of nodes) {
      const b = bodies[n.id] ?? "";
      const nb = b.replace(/\[\[([^\]|#]+)([^\]]*)\]\]/g, (m, t: string, rest: string) =>
        t.trim().toLowerCase() === String(a.old).toLowerCase() ? `[[${me.title}${rest}]]` : m,
      );
      if (nb !== b) {
        bodies[n.id] = nb;
        k++;
      }
    }
    return k;
  },
  note_backlinks: (a) =>
    nodes
      .filter(
        (n) =>
          n.deletedAt === null &&
          n.id !== a.id &&
          [...(bodies[n.id] ?? "").matchAll(/\[\[([^\]|]+)/g)].some((m) => resolveLink(nodes, m[1])?.id === a.id),
      )
      .map((n) => demoHit(n, "[[")),
  notes_tags: () => {
    const c: Record<string, number> = {};
    for (const n of nodes) if (n.deletedAt === null) for (const t of tagsOf(shownBody(n.id))) c[t] = (c[t] ?? 0) + 1;
    return Object.entries(c)
      .sort()
      .map(([tag, count]) => ({ tag, count }));
  },
  notes_by_tag: (a) =>
    nodes
      .filter(
        (n) => n.deletedAt === null && tagsOf(shownBody(n.id)).some((t) => t === a.tag || t.startsWith(`${a.tag}/`)),
      )
      .map((n) => demoHit(n, `#${a.tag}`)),
  notes_search: (a) => {
    const words = String(a.query).toLowerCase().split(/\s+/).filter(Boolean);
    return nodes
      .filter(
        (n) =>
          n.deletedAt === null && words.every((w) => `${shownTitle(n)} ${shownBody(n.id)}`.toLowerCase().includes(w)),
      )
      .map((n) => {
        const body = shownBody(n.id).replace(/\s+/g, " ");
        const i = Math.max(0, body.toLowerCase().indexOf(words[0]) - 40);
        const path: string[] = [];
        for (let p = n.parentId; p; p = nodeOf(p).parentId) path.unshift(nodeOf(p).title);
        return {
          id: n.id,
          kind: n.kind,
          title: n.title,
          icon: n.icon,
          snippet: (i ? "…" : "") + body.slice(i, i + 140),
          path,
        };
      });
  },
  note_from_message: (a) => {
    let f = kidsOf(null).find((n) => n.kind === "folder" && n.title === a.folderTitle);
    if (!f) {
      addNode(`n${++seq}`, null, "folder", String(a.folderTitle));
      f = nodes.at(-1)!;
    }
    const m = messages.find((x) => x.id === a.messageId)!;
    const id = `n${++seq}`;
    addNode(id, f.id, "note", plain(m.body.split("\n")[0]), "", m.body);
    return nodeOf(id);
  },
  notes_set_storage: () => nodes.filter((n) => n.deletedAt === null).length,
  flow_agents_status: () => [
    {
      id: "claude",
      name: "Claude Code",
      path: "~/.local/bin/claude",
      version: "2.1.334",
      signedIn: true,
      hasKey: false,
      keyEnv: "ANTHROPIC_API_KEY",
      install: "curl -fsSL https://claude.ai/install.sh | bash",
      missing: null,
    },
    {
      id: "opencode",
      name: "OpenCode",
      path: null,
      version: null,
      signedIn: null,
      hasKey: false,
      keyEnv: null,
      install: "curl -fsSL https://opencode.ai/v2/install | bash",
      missing: null,
    },
    {
      id: "gemini",
      name: "Gemini CLI",
      path: null,
      version: null,
      signedIn: false,
      hasKey: false,
      keyEnv: "GEMINI_API_KEY",
      install: 'npm install -g --prefix "$HOME/.local" @google/gemini-cli',
      missing: "npm",
    },
    {
      id: "codex",
      name: "Codex",
      path: "~/.local/bin/codex",
      version: "0.98.0",
      signedIn: false,
      hasKey: true,
      keyEnv: "OPENAI_API_KEY",
      install: "curl -fsSL https://chatgpt.com/codex/install.sh | sh",
      missing: null,
    },
  ],
  flow_agent_key_set: () => undefined,
  flow_agent_install: () => ({ ...channels[0], id: 99, name: "Встановлення OpenCode" }),
  flow_logs_open: () => undefined,
  flow_claude_dir: () => ({ chosen: "~/demo/claude-data", effective: "~/demo/claude-data", available: true }),
  local_info: () => ({
    config: localConfig,
    status: localStatus,
    models: ["gemma-4-26b-a4b-it.Q4_K_M.gguf"],
    variant: "cuda",
    variantSize: 573_000_000,
    installed: LOCAL,
    remoteKey: false,
  }),
  local_config_save: (a) => {
    Object.assign(localConfig, a.config as object);
  },
  local_key_set: () => undefined,
  local_models: () => ["gemma-4-26b-a4b-it.Q4_K_M.gguf"],
  local_start: () => {
    localStatus = { state: "ready", model: "gemma-4-26b-a4b-it.Q4_K_M.gguf", context: 65536 };
  },
  local_stop: () => {
    localStatus = { state: "stopped" };
  },
  local_remote_models: () => ["gemma-4-26b"],
  local_history: (a) => (a.conversation === "dc1" ? (LOCAL_FRESH ? [...localPlayed] : localHistory) : []),
  local_conversations: (a) => ({
    project: "dir:бот замовлень",
    auto: "dir:бот замовлень",
    manual: false,
    // A video (?localFresh=1) starts on a new conversation: the played one is listed once its first message is sent.
    list: a.channel === 6 ? (LOCAL_FRESH && !localPlayed.length ? [] : localConvs) : [],
  }),
  local_project_set: () => undefined,
  local_delete: () => undefined,
  local_busy: () =>
    LOCAL && !LOCAL_FRESH
      ? { channels: [6], conversations: { 6: "dc1" }, asks: [localAsk] }
      : { channels: [], conversations: {}, asks: [] },
  local_send: () => "dc1",
  remote_host_state: () => structuredClone(accessState),
  remote_host_firewall: (a) => flowFirewall(!!a.code),
  remote_host_log: () => accessLog,
  remote_host_switch: (a) => {
    Object.assign(accessState, { on: a.on, running: a.on, pairing: null, error: null });
  },
  remote_host_pair: (a) => {
    accessState.pairing = accessWindow(
      a.phone
        ? { svg: demoQr(), text: "WFR1:DEMO-DEMO-DEMO-DEMO" }
        : { address: "192.168.1.24:47910", code: "DEMO1-DEMO2" },
    );
  },
  remote_host_pair_cancel: () => {
    accessState.pairing = null;
  },
  remote_host_approve: () => {
    accessState.pairing = null;
  },
  remote_host_refuse: () => {
    accessState.pairing = accessWindow({ ended: "refused" });
  },
  remote_host_set_level: () => undefined,
  remote_host_revoke: () => undefined,
  remote_host_disconnect_all: () => 1,
  local_peers: () => localPeers,
  local_peers_on: (a) => ({ ...localPeers, on: a.on }),
  local_pair_start: () => "K7Q2M-X9DPA",
  local_pair_cancel: () => undefined,
  local_pair_join: () => "laptop",
  local_peer_allow: () => undefined,
  local_peer_refuse: () => undefined,
  local_peer_forget: () => undefined,
  local_peer_address: () => undefined,
  local_turn_stop: () => undefined,
  local_answer: () => undefined,
  flow_agents: () => [
    { id: "claude", name: "Claude Code" },
    { id: "opencode", name: "OpenCode" },
    { id: "gemini", name: "Gemini CLI" },
    { id: "codex", name: "Codex" },
    { id: "local", name: "" },
    { id: "custom", name: "" },
  ],
  flow_channels: () => channels,
  flow_channel_rename: (a) =>
    Object.assign(
      channels.find((c) => c.id === a.id)!,
      { name: a.name as string },
    ),
  flow_channel_save: (a) => {
    const c = {
      id: (a.id as number) ?? channels.length + 1,
      name: a.name as string,
      dir: a.dir as string,
      agent: a.agent as string,
      command: a.command as string,
      position: channels.length,
      createdAt: Date.now(),
      running: false,
      unread: false,
      exit: null,
    };
    const i = channels.findIndex((x) => x.id === c.id);
    if (i >= 0) channels[i] = { ...channels[i], ...c, running: channels[i].running };
    else channels.push(c);
    return c;
  },
  flow_terminal_create: (a) => {
    const used = new Set(channels.map((c) => c.name));
    let n = 1;
    while (used.has(`${a.base} ${n}`)) n++;
    const c = {
      id: Math.max(0, ...channels.map((x) => x.id)) + 1,
      name: `${a.base} ${n}`,
      dir: "~",
      agent: "custom",
      command: "",
      position: channels.length,
      createdAt: Date.now(),
      running: false,
      unread: false,
      waiting: false,
      tmux: false,
      exit: null,
    };
    channels.push(c);
    return c;
  },
  flow_channel_delete: (a) => {
    channels.splice(
      channels.findIndex((c) => c.id === a.id),
      1,
    );
  },
  flow_channel_reorder: (a) => {
    const ids = a.ids as number[];
    channels.sort((x, y) => ids.indexOf(x.id) - ids.indexOf(y.id));
    return channels;
  },
  flow_start: (a) => {
    const c = channels.find((x) => x.id === a.id)!;
    Object.assign(c, { running: true, exit: null });
    screens[c.id] = startScreen(c);
  },
  flow_stop: (a) => {
    Object.assign(
      channels.find((x) => x.id === a.id)!,
      { running: false, exit: 0 },
    );
  },
  flow_attach: (a) => {
    const c = channels.find((x) => x.id === a.id)!;
    c.unread = false;
    const send = (a.onData as { onmessage: (m: number[]) => void }).onmessage;
    // Like the core: a title (in the demo always "full screen") and the saved screen.
    const screen = `${E}?25h${screens[c.id] ?? ""}`;
    const body = new TextEncoder().encode(EN ? toEn(screen) : screen);
    const head = new Uint8Array(21);
    const v = new DataView(head.buffer);
    v.setBigUint64(9, BigInt(body.length), true);
    v.setUint16(17, 160, true);
    v.setUint16(19, 45, true);
    setTimeout(() => send([...head, ...body]), 30);
    senders[c.id] = (bytes) => send(bytes);
  },
  flow_detach: () => undefined,
  flow_input: () => undefined,
  flow_resize: () => undefined,
  flow_tmux_available: () => true,
  flow_shells: () => [
    { path: "/bin/bash", name: "bash" },
    { path: "/usr/bin/zsh", name: "zsh" },
  ],
  // "Channel text": the agent's whole history — longer than the screen; ?chanText=xterm — a channel without tmux (text from xterm.js).
  flow_text: () =>
    q.get("chanText") === "xterm"
      ? null
      : [
          "● Перелік замовлень готовий:",
          ...Array.from({ length: 160 }, (_, i) => `  рядок історії ${i + 1}: замовлення №${118 + i} — спечено`),
          "Усе перевірено.",
        ].join("\n"),
  flow_git: (a) => {
    const dir = a.dir as string;
    const ok = (name: string, extra = {}) => ({
      name,
      url: `ssh://git@${name}.example/demo/x.git`,
      state: "ok",
      missingBranch: false,
      ahead: 0,
      behind: 0,
      newerUnknown: false,
      missingTags: [],
      ...extra,
    });
    const st: Record<string, unknown> = {
      [`${ROOT}/Сайт пекарні`]: {
        local: { branch: "main", head: "a1", changed: 2, untracked: 1, tags: ["v1.4.0"] },
        remotes: [
          ok("origin"),
          {
            name: "backup",
            url: "ssh://git@git.example/demo/bakery.git",
            state: "unreachable",
            reason: "немає відповіді",
          },
        ],
      },
      [`${ROOT}/Бот замовлень`]: {
        local: { branch: "main", head: "b2", changed: 0, untracked: 0, tags: ["v1.2.0"] },
        remotes: [ok("origin"), ok("backup", { ahead: 3, missingTags: ["v1.2.0"] })],
      },
    };
    const x = st[dir] as { local: unknown; remotes: unknown } | undefined;
    return { dir, local: x?.local ?? null, remotes: a.remotes && x ? x.remotes : null };
  },
  flow_ls: (a) => ({ root: ROOT, dir: (a.path as string) ?? ROOT, entries: ls((a.path as string) ?? ROOT) }),
  flow_read: (a) =>
    mdFiles[a.path as string] ?? `# ${String(a.path).split("/").pop()?.replace(/\.md$/, "")}\n\nТекст нотатки.`,
  flow_save: (a) => {
    mdFiles[a.path as string] = a.content as string;
  },
  "plugin:event|listen": () => ++seq,
  "plugin:event|unlisten": () => undefined,
  "plugin:autostart|is_enabled": () => false,
};

// UI error handler, for viewing in themes: with ?crash=page the render of the "Sync" page fails (together with
// page=settings&tab=4), with ?crash=root the login screen (together with locked=1). A field that throws on read makes
// the render fail exactly where it is read.
const boom = <T extends object>(o: T, key: string): T =>
  Object.defineProperty({ ...o }, key, {
    get() {
      throw new TypeError("demo");
    },
    enumerable: true,
  });
if (q.get("crash") === "page") {
  const orig = handlers.sync_status;
  handlers.sync_status = (a) => boom(orig(a) as object, "state");
}
if (q.get("crash") === "root") {
  const orig = handlers.profiles_list;
  handlers.profiles_list = (a) => {
    const v = orig(a) as { profiles: object[] };
    return { ...v, profiles: v.profiles.map((p) => boom(p, "name")) };
  };
}

// Paths and names the UI passes back into the fake (Flow folder, .md file) are mapped back to the Ukrainian data keys.
const PATH_ARGS = ["path", "dir", "base"];
// Changes exchanged between the two "PC + phone" video pages (?rec=1): followed by the state of entries and tasks.
const SHARED = new Set([
  "message_send",
  "task_start_for_message",
  "task_action",
  "process_cancel",
  "chat_step",
  "event_set_status",
  "message_mark",
]);
// ?cancelled=1 — the first two chat entries of today are cancelled.
if (q.get("cancelled"))
  for (const m of messages.filter((x) => x.kind === "text" && x.day === today).slice(0, 2)) m.cancelled = true;
const share = REC ? new BroadcastChannel("wf-demo-sync") : null;
mockIPC(
  (cmd, args) => {
    const h = handlers[cmd];
    if (!h) {
      console.warn("demo: no fake for", cmd);
      return null;
    }
    // Bytes (attachment_put) are passed as is: a {...} copy would turn them into an object with numeric keys.
    const a = (ArrayBuffer.isView(args) || args instanceof ArrayBuffer ? args : { ...(args ?? {}) }) as Record<
      string,
      unknown
    >;
    if (EN && !ArrayBuffer.isView(a))
      for (const k of PATH_ARGS) if (typeof a[k] === "string") a[k] = fromEn(a[k] as string);
    const out = h(a);
    if (share && SHARED.has(cmd))
      share.postMessage({
        messages: JSON.parse(JSON.stringify(messages.map((m) => ({ ...m, task: m.task?.id ?? null })))),
        tasks: JSON.parse(JSON.stringify(tasks)),
        steps: JSON.parse(JSON.stringify(steps)),
        events: JSON.parse(JSON.stringify(events)),
      });
    if (!EN) return out;
    return out instanceof Promise ? out.then(toEn) : toEn(out);
  },
  { shouldMockEvents: REC || REMOTE !== null },
);
mockConvertFileSrc("linux");
// Note files in the demo come from the static folder e2e/media (banner, embedded photos).
{
  const internals = (
    window as unknown as { __TAURI_INTERNALS__: { convertFileSrc: (p: string, proto?: string) => string } }
  ).__TAURI_INTERNALS__;
  const orig = internals.convertFileSrc;
  internals.convertFileSrc = (p, proto) =>
    proto === "wffile" && p.startsWith("vault/")
      ? `/e2e/media/${encodeURIComponent(p.slice(6))}`
      : (demoFiles.get(p) ?? orig(p, proto));
}
(window as unknown as { isTauri: boolean }).isTauri = true;

// Log in automatically (any password works in the demo): type it into the field and press the login button.
function autoLogin(n = 0) {
  const input = document.querySelector<HTMLInputElement>('.auth input[type="password"]');
  if (!input) {
    if (n < 60 && !document.querySelector(".shell")) setTimeout(() => autoLogin(n + 1), 50);
    return;
  }
  Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, "demo-password");
  input.dispatchEvent(new Event("input", { bubbles: true }));
  input.form?.requestSubmit();
}
if (!q.get("locked")) autoLogin();

const page = q.get("page");
if (page) {
  // Switch the page after the first render: left-bar buttons have title = page name in any UI
  // language.
  const key = `nav.${page}` as Key;
  const names = new Set(
    Object.values(DICTS)
      .map((d) => d[key])
      .filter(Boolean),
  );
  const tryClick = (n = 0) => {
    const b = [...document.querySelectorAll<HTMLButtonElement>(".nav-item")].find((x) => names.has(x.title));
    if (b) b.click();
    else if (n < 100) setTimeout(() => tryClick(n + 1), 50);
  };
  tryClick();
}

await import("../src/main.tsx");

// Promo video recording (?rec=1, e2e/demo-video.mjs): changes from the second page (a phone next to the PC) arrive as
// "foreign sync changes" — the same core sync-changed event as in the app; the agent "types" into the terminal in chunks;
// a channel "waits for a reply"; Citadel frost without the 45 s wait. None of this is enabled outside ?rec=1.
if (REC) {
  const { emit } = await import("@tauri-apps/api/event");
  type Shared = {
    messages: (Omit<(typeof messages)[number], "task"> & { task: number | null })[];
    tasks: typeof tasks;
    steps: typeof steps;
    events: typeof events;
  };
  share!.onmessage = (ev: MessageEvent<Shared>) => {
    const d = ev.data;
    for (const t of d.tasks) {
      const x = tasks.find((y) => y.id === t.id);
      if (x) Object.assign(x, t);
      else tasks.push(t);
    }
    for (const m of d.messages) {
      const full = { ...m, task: tasks.find((t) => t.id === m.task) ?? null };
      const x = messages.find((y) => y.id === m.id);
      if (x) Object.assign(x, full);
      else messages.push(full as never);
    }
    for (const [k, v] of Object.entries(d.steps)) steps[k] = v;
    for (const e of d.events) {
      const x = events.find((y) => y.id === e.id);
      if (x) Object.assign(x, e);
      else events.push(e);
    }
    void emit("sync-changed", ["messages", "tasks", "task_intervals", "process_steps", "events"]);
  };
  const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
  Object.assign(window, {
    __demo: {
      /** The agent "types" text into the channel a few characters at a time (like real output), pausing at line ends. */
      agentType: async (id: number, text: string, cps = 90) => {
        // eslint-disable-next-line no-control-regex -- terminal color sequences (ESC)
        for (const part of text.match(/\x1b\[[0-9;]*m|\r\n|[^\x1b\r]{1,4}/g) ?? []) {
          screens[id] = (screens[id] ?? "") + part;
          senders[id]?.([...new TextEncoder().encode(part)]);
          await sleep(part === "\r\n" ? 260 : part.startsWith("\x1b") ? 0 : (1000 / cps) * part.length);
        }
      },
      /** An event of the own agent in channel 6 (`local-agent`, like the core sends while a turn runs); a finished
       *  message is also kept for the history the view reloads at the end of the turn. "ask" asks to write bot.py. */
      local: (ev: Record<string, unknown>) => {
        if (ev.kind === "message") localPlayed.push(ev.message as Record<string, unknown>);
        const e = ev.kind === "ask" ? { kind: "ask", id: localAsk.id, ask: localAsk.ask } : ev;
        void emit("local-agent", { channel: 6, conversation: "dc1", ...e });
      },
      /** The channel waits for the user's reply (highlighted in the channel list) — like the core flow-status event. */
      waiting: (id: number, on: boolean) => {
        const c = channels.find((x) => x.id === id) as { waiting?: boolean; unread: boolean } | undefined;
        if (c) Object.assign(c, { waiting: on, unread: on });
        void emit("flow-status", { kind: on ? "waiting" : "running", id });
      },
      /** Channel screen before display (the agent has not started replying yet) — agentType appends the rest. */
      screen: (id: number, text: string) => {
        screens[id] = text;
      },
      /** Citadel frost grows now and in 3 s instead of 40 (in the app — after 45 s of inactivity, ThemeFx FROST_IDLE_MS). */
      idle: (on: boolean) => {
        if (!document.getElementById("demo-idle")) {
          const st = document.createElement("style");
          st.id = "demo-idle";
          st.textContent =
            ':root[data-style="citadel"][data-idle="1"] :is(.side, .topbar, .flow-channels, .right > *)::before { transition-duration: 3s, 2s !important; }';
          document.head.append(st);
        }
        if (on) document.documentElement.dataset.idle = "1";
        else delete document.documentElement.dataset.idle;
      },
    },
  });
}

// ?layout=1: layout check for e2e/layout-check.sh: no chat bubble extends beyond the feed.
/**
 * A button label wider than the button itself. Measured by content (Range), not scrollWidth, which a decorative
 * animation (the shine sweeping across a button in Cybermorph) inflates depending on the frame.
 */
function textOverflows(b: HTMLElement): boolean {
  if (!b.offsetWidth) return false;
  const r = document.createRange();
  r.selectNodeContents(b);
  return r.getBoundingClientRect().width > b.clientWidth + 1;
}

/**
 * Real (not virtual) image work in progress right now (photo decoding and compression). While the page is idle, Chrome
 * with --virtual-time-budget fast-forwards virtual time straight to the next timer, so under load the 6 s notification
 * wait could expire before the photo crop reached "Save". While such work is running, virtual time therefore advances
 * no faster than real time: each step is a request to the demo server (virtual time stands still until it completes)
 * and a 4 ms gap in which the work progresses. Holding virtual time completely would stop the work too, because its
 * completion also follows virtual time.
 */
const realWork = { pending: 0, stage: "start", pacing: false };
const paceVirtualTime = async () => {
  if (realWork.pacing) return;
  realWork.pacing = true;
  while (realWork.pending) {
    await fetch("/e2e/demo-server.sh", { method: "HEAD", cache: "no-store" }).catch(() => undefined);
    await new Promise((r) => setTimeout(r, 4));
  }
  realWork.pacing = false;
};
const trackReal =
  <A extends unknown[], R>(f: (...a: A) => Promise<R>) =>
  (...a: A): Promise<R> => {
    realWork.pending++;
    void paceVirtualTime();
    return f(...a).finally(() => {
      realWork.pending--;
    });
  };

// The result goes to the data-layout attribute on <body>: "ok" or a list of bubbles that overflowed.
if (q.get("layout") && REMOTE) void remoteLayout();
else if (REMOTE && q.get("rview")) void openRemoteView();
else if (q.get("layout")) {
  // Measure only a stable layout: fonts loaded, animations and transitions stopped in their final state. Otherwise the
  // cyber button shine (::after with translateX up to 330 %) inflates the main button's scrollWidth, even though the
  // label fits and the shine is clipped (overflow: hidden).
  const settle = async () => {
    await document.fonts.ready;
    const st = document.createElement("style");
    st.textContent = "*, *::before, *::after { animation: none !important; transition: none !important; }";
    document.head.append(st);
    void document.body.offsetWidth; // style recalculation — the measurement below sees the stopped state
  };
  // ?lamp=1 (chat): click a topic message, then its first item — checks the "dim lamp" of the selection.
  const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
  const pickFirst = async (sel: string, done: string) => {
    for (const el of [...document.querySelectorAll<HTMLElement>(sel)].slice(0, 12)) {
      el.click();
      await wait(120);
      if (document.querySelector(done)) return true;
    }
    return false;
  };
  const picking = q.get("lamp")
    ? wait(1200).then(async () => {
        if (!(await pickFirst(".chat-main .msg-wrap:not(.msg-topic) > .msg-card", ".msg-selected > .msg-card")))
          return "no-topic";
        if (!(await pickFirst(".chat-main .msg-topic .step-bubble", ".step-selected > .step-bubble"))) return "no-step";
        return "";
      })
    : q.get("timerPick")
      ? wait(1200).then(async () => {
          // Clicking the timer above the feed selects its process: the timer is marked, the entry is selected.
          if (!(await pickFirst(".active-task.pickable", ".active-task.selected"))) return "no-timer-pick";
          const chip = document.querySelector<HTMLElement>(".active-task.selected")!;
          if (getComputedStyle(chip).outlineStyle !== "solid" || !document.querySelector(".msg-selected > .msg-card"))
            return "no-timer-lamp";
          return "";
        })
      : q.get("toast")
        ? (async () => {
            // ?toast=long: wait for the save-error notification (the crop dialog does not open immediately). 6 s
            // of virtual time; while real image work is running, it advances no faster than real time (realWork).
            // The error names the stage where it stopped: no-toast:<stage>.
            for (let i = 0; i < 60; i++) {
              if (document.querySelector(".toast")) {
                await wait(300);
                return "";
              }
              await wait(100);
            }
            return `no-toast:${realWork.stage}`;
          })()
        : Promise.resolve("");
  setTimeout(
    () =>
      void Promise.all([picking, settle()]).then(([pickErr]) => {
        if (pickErr) {
          document.body.dataset.layout = pickErr;
          return;
        }
        // The selected item glows with the accent (inset-shadow fill and glow), an unselected one does not; a topic without an item doesn't either.
        if (q.get("lamp")) {
          const shadow = (s: string) => {
            const el = document.querySelector(s);
            return el ? getComputedStyle(el).boxShadow : "none";
          };
          const on = shadow(".step-selected > .step-bubble");
          const off = shadow(".step-msg:not(.step-selected) > .step-bubble");
          if (
            !/inset/.test(on) ||
            on === off ||
            getComputedStyle(document.querySelector(".step-selected > .step-bubble")!).outlineStyle !== "solid"
          ) {
            document.body.dataset.layout = "no-lamp";
            return;
          }
          // Clicking the topic again selects the topic itself — now it glows.
          const card = document.querySelector<HTMLElement>(".msg-topic > .msg-card");
          card?.click();
        }
        void (q.get("lamp") ? wait(150) : Promise.resolve()).then(() => {
          if (q.get("lamp")) {
            const sel = document.querySelector(".msg-selected > .msg-card");
            const other = document.querySelector(".msg-wrap:not(.msg-selected) > .msg-card");
            const on = sel ? getComputedStyle(sel).boxShadow : "none";
            if (!/inset/.test(on) || on === (other ? getComputedStyle(other).boxShadow : "none")) {
              document.body.dataset.layout = "no-lamp-topic";
              return;
            }
            sel?.scrollIntoView({ block: "center" }); // for the screenshot: selection in the middle of the feed
          }
          // Chat: bubbles no wider than the feed; planner: cells and events stay within the page.
          const planner = q.get("page") === "planner";
          const notes = q.get("page") === "notes";
          const flow = q.get("page") === "flow";
          const settingsPage = q.get("page") === "settings";
          const statsPage = q.get("page") === "stats";
          // Processes and report: cards and step rows stay within the page.
          const plainPage = q.get("page") === "processes" || q.get("page") === "report";
          const feed = document.querySelector<HTMLElement>(
            planner || notes || flow || settingsPage || statsPage || plainPage ? "main.main" : ".chat-main .page",
          );
          if (!feed) {
            document.body.dataset.layout = "no-feed";
            return;
          }
          const box = feed.getBoundingClientRect();
          const sel = planner
            ? ".plan-cell, .plan-ev, .plan-week-day, .plan-col"
            : notes
              ? ".note-row, .notes-side, .note-editor, .note-toolbar, .note-body > *, .note-title-input"
              : flow
                ? ".flow-channel, .flow-head, .flow-term, .flow-term .xterm-screen, .flow-note"
                : settingsPage
                  ? ".settings-nav .nav-item, .settings-nav, .settings-body"
                  : // Stats: cards, period controls and day timeline rows stay within the page.
                    statsPage
                    ? ".content-card, .stats-controls > *, .stats-custom > *, .day-tl-row, .day-tl-bar"
                    : plainPage
                      ? ".main > .topbar + * > *, .main > .topbar + * .btn, .main > .topbar + * .md"
                      : ".content-card";
          const items = [...feed.querySelectorAll<HTMLElement>(sel)];
          // An empty result means the page did not render, which is a failure.
          // Terminal: DOM rows or a GPU-rendered canvas.
          // Hosting flow: after the click there must be the "This PC is hosting" card, not the connection form.
          if (
            q.get("syncShare") &&
            (!feed.querySelector("[data-testid=hub-status]") || document.querySelector(".modal"))
          ) {
            document.body.dataset.layout = "no-hub-card";
            return;
          }
          if (
            !items.length ||
            (planner && !feed.querySelector(".plan-ev")) ||
            (notes && !feed.querySelector(".note-body > *")) ||
            (flow && !feed.querySelector(".xterm-rows > div, .xterm-screen canvas")) ||
            (statsPage && q.get("statsPeriod") === "day" && !feed.querySelector(".day-tl-bar"))
          ) {
            document.body.dataset.layout = "empty";
            return;
          }
          const bad = items.filter((el) => {
            const r = el.getBoundingClientRect();
            // Hidden elements (on phones, the settings section list while a section is open) are not checked.
            if (!r.width && !r.height) return false;
            return r.left < box.left - 1 || r.right > box.right + 1;
          });
          // Flow: the terminal screen (all rows, including the bottom one) is fully inside the frame.
          if (flow) {
            for (const term of feed.querySelectorAll<HTMLElement>(".flow-term")) {
              const screen = term.querySelector<HTMLElement>(".xterm-screen");
              if (!screen) continue;
              const r = term.getBoundingClientRect();
              const cs = getComputedStyle(term);
              const inner = r.bottom - parseFloat(cs.borderBottomWidth) - parseFloat(cs.paddingBottom);
              const innerRight = r.right - parseFloat(cs.borderRightWidth) - parseFloat(cs.paddingRight);
              const s = screen.getBoundingClientRect();
              if (s.bottom > inner + 1 || s.right > innerRight + 1) bad.push(screen);
            }
          }
          // Settings: the section menu shows names even when the app's section bar is collapsed to icons. A name is
          // shown when it is drawn and not squeezed below 20 px or below its own width, whichever is less: a short name
          // in a narrow font (Bengali in FreeSans) is under 20 px, and a long one may end in an ellipsis.
          if (settingsPage)
            bad.push(
              ...[...feed.querySelectorAll<HTMLElement>(".settings-nav .nav-item")].filter(
                (b) =>
                  b.offsetWidth &&
                  ![...b.querySelectorAll("span")].some(
                    (x) =>
                      x.offsetWidth > 0 && x.textContent?.trim() && x.offsetWidth + 1 >= Math.min(x.scrollWidth, 20),
                  ),
              ),
            );
          // Contents of the top card, section bar and right column do not overflow their card.
          const within = (outer: Element | null, kids: Iterable<Element>) => {
            if (!outer || !(outer as HTMLElement).offsetWidth) return;
            const o = outer.getBoundingClientRect();
            for (const k of kids) {
              const r = k.getBoundingClientRect();
              if (r.width && (r.left < o.left - 1 || r.right > o.right + 1)) bad.push(k as HTMLElement);
            }
          };
          within(document.querySelector(".topbar"), document.querySelectorAll(".topbar > *, .topbar-actions > *"));
          // On a phone the buttons are in their own box: a box that scrolls sideways hides the last ones at its edge.
          const actions = document.querySelector<HTMLElement>(".topbar-actions");
          if (actions && actions.scrollWidth > actions.clientWidth + 1) bad.push(actions);
          // The report on a phone: all its buttons stand in one row.
          if (actions && q.get("page") === "report" && window.innerWidth <= 640) {
            const tops = [...actions.children].map((k) => k.getBoundingClientRect());
            if (tops.some((r) => r.top >= tops[0].bottom - 2 || r.width < 36)) bad.push(actions);
          }
          // Narrow desktop window (900–1280 px): the page title does not shrink to zero, top card button labels are no
          // wider than the buttons, the chat input is usable for typing, the page does not shift sideways.
          const title = document.querySelector<HTMLElement>(".topbar h1");
          if (title && title.offsetWidth < 60 && title.textContent?.trim()) bad.push(title);
          bad.push(...[...document.querySelectorAll<HTMLElement>(".topbar .btn")].filter(textOverflows));
          // Statistics: the big number stays inside its tile ("126 h 22 min" in a narrow window).
          bad.push(...[...document.querySelectorAll<HTMLElement>(".kpi-value")].filter(textOverflows));
          // The conversation search label is fully visible next to its shortcut; the ring label stays inside the ring.
          const label = document.querySelector<HTMLElement>(".search-field span");
          if (label?.offsetWidth && label.scrollWidth > label.clientWidth + 1) bad.push(label.parentElement!);
          const ringLabel = document.querySelector<SVGTextElement>(".mring-svg .rl");
          if (ringLabel?.getComputedTextLength && ringLabel.getComputedTextLength() > 74)
            bad.push(ringLabel.closest<HTMLElement>(".mring")!);
          // The top card on desktop is one row: from 900 px and with the right column open the buttons don't wrap to a
          // second row.
          const bar = document.querySelector<HTMLElement>(".topbar");
          if (bar && window.innerWidth > 820) {
            const tops = [
              ...bar.querySelectorAll<HTMLElement>(":scope > :not(.topbar-actions), :scope > .topbar-actions > *"),
            ]
              .filter((k) => k.offsetWidth)
              .map((k) => k.getBoundingClientRect());
            if (tops.some((r) => r.top >= tops[0].bottom - 2)) bad.push(bar);
          }
          const composer = document.querySelector<HTMLElement>(".chat-main textarea");
          const enough = window.innerWidth <= 640 ? window.innerWidth / 2 : 220;
          if (composer && composer.offsetWidth < enough) bad.push(composer);
          const pageBox = document.querySelector<HTMLElement>(".main > .topbar + :not(.help-panel)");
          if (pageBox && pageBox.scrollWidth > pageBox.clientWidth + 1) bad.push(pageBox);
          // Sync: the hosting card, connection paths, firewall commands and fields stay within the section, button labels
          // no wider than the buttons (light theme and themed styles, desktop and phone width).
          if (settingsPage) {
            const body = feed.querySelector(".settings-body");
            within(
              body,
              feed.querySelectorAll(
                ".settings-body .inset, .settings-body .field, .settings-body .btn, .settings-body .seg, .settings-body pre, .settings-body details, .settings-body .badge",
              ),
            );
            bad.push(...[...feed.querySelectorAll<HTMLElement>(".settings-body .btn")].filter(textOverflows));
          }
          // Dialogs and the login card are opaque: at least one background layer is nearly opaque, or everything under
          // the dialog is blurred (Frosted Glass: blur over a dim overlay).
          const opaque = (el: HTMLElement) => {
            const cs = getComputedStyle(el);
            const alphas = [
              ...`${cs.backgroundColor} ${cs.backgroundImage}`.matchAll(/(?:rgba?|color)\(([^)]*)\)/g),
            ].map(([, v]) => {
              const p = v
                .replace("/", " ")
                .split(/[\s,]+/)
                .filter(Boolean);
              const n = v.startsWith("srgb") ? 5 : 4;
              return p.length >= n ? Number(p[n - 1]) : 1;
            });
            const blurred = (x: Element | null) => !!x && /blur/.test(getComputedStyle(x).backdropFilter);
            return Math.max(0, ...alphas) >= 0.85 || blurred(el.closest(".backdrop"));
          };
          if (q.get("prof") && q.get("prof") !== "menu" && !document.querySelector(".modal")) bad.push(document.body);
          // "Channel text" (?chanText): the dialog fits the screen, the text is complete (first and last history lines),
          // the text field and buttons are inside the dialog, scrolled to the bottom (newest visible).
          if (q.get("chanText")) {
            const modal = document.querySelector<HTMLElement>(".modal");
            const pre = modal?.querySelector<HTMLElement>(".channel-text");
            const text = pre?.textContent ?? "";
            const full =
              q.get("chanText") === "xterm"
                ? text.trim().length > 0
                : text.startsWith("● Перелік") && text.endsWith("Усе перевірено.");
            if (!modal || !pre || !full) bad.push(modal ?? document.body);
            else {
              within(modal, modal.querySelectorAll(".channel-text, .modal-foot .btn"));
              const r = modal.getBoundingClientRect();
              if (r.left < 0 || r.right > window.innerWidth + 1 || r.bottom > window.innerHeight + 1) bad.push(modal);
              if (pre.scrollHeight > pre.clientHeight + 2 && pre.scrollTop + pre.clientHeight < pre.scrollHeight - 2)
                bad.push(pre);
            }
          }
          // Pasted table (?paste=table): sent with tabs it renders as a 4×3 table within the feed (wider ones scroll
          // inside), and a paste from the clipboard lands in the input as a markdown table.
          if (q.get("paste") === "table") {
            const tsv = [...feed.querySelectorAll<HTMLElement>(".msg-md table")].find((t) =>
              t.textContent?.includes("Пані Вигадана"),
            );
            if (!tsv || tsv.querySelectorAll("tr").length !== 3 || tsv.querySelectorAll("th").length !== 4)
              bad.push(document.body);
            else {
              const r = tsv.getBoundingClientRect();
              if (r.left < box.left - 1 || r.right > box.right + 1) bad.push(tsv);
            }
            const field = document.querySelector<HTMLTextAreaElement>(".chat-main textarea");
            if (!field || !field.value.startsWith("| Дата | Замовник |") || !field.value.includes("| --- |"))
              bad.push(field ?? document.body);
          }
          // Profile menu (?prof=menu): every item is fully visible and nothing (a glass page panel) is laid over it,
          // i.e. the element at the center and near the right edge of the item belongs to the menu itself.
          if (q.get("prof") === "menu") {
            const items = [...document.querySelectorAll<HTMLElement>(".popover .menu-item")];
            if (!items.length) bad.push(document.body);
            for (const it of items) {
              const r = it.getBoundingClientRect();
              for (const x of [r.left + r.width / 2, r.right - 6]) {
                const hit = document.elementFromPoint(x, r.top + r.height / 2);
                if (!hit || !hit.closest(".popover")) {
                  bad.push(it);
                  break;
                }
              }
            }
          }
          // Photo crop dialog: the round frame is drawn, the photo area, slider and buttons are within the dialog, the dialog within the screen.
          if (q.get("avatarCrop")) {
            const modal = document.querySelector<HTMLElement>(".modal");
            if (!modal || !document.querySelector(".reactEasyCrop_CropArea")) bad.push(document.body);
            else {
              within(modal, modal.querySelectorAll(".avatar-crop-area, .avatar-zoom > *, .modal-foot .btn"));
              const r = modal.getBoundingClientRect();
              if (r.left < 0 || r.right > window.innerWidth + 1 || r.bottom > window.innerHeight + 1) bad.push(modal);
            }
          }
          // Notification (?toast=long): present, within the screen, text wraps; on phones it does not cover the dialog
          // buttons and the bottom sections.
          if (q.get("toast")) {
            const toasts = [...document.querySelectorAll<HTMLElement>(".toast")];
            if (!toasts.length) bad.push(document.body);
            const hit = (a: DOMRect, b: DOMRect) =>
              a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;
            for (const t of toasts) {
              const r = t.getBoundingClientRect();
              // Text stays within the notification (measuring the text itself: in Grimoire the ink wrapper deliberately sticks out).
              const range = document.createRange();
              range.selectNodeContents(t.querySelector(".ink-in") ?? t);
              const tr = range.getBoundingClientRect();
              if (
                r.left < 0 ||
                r.right > window.innerWidth + 1 ||
                r.top < 0 ||
                r.bottom > window.innerHeight + 1 ||
                tr.left < r.left - 1 ||
                tr.right > r.right + 1
              )
                bad.push(t);
              if (window.innerWidth <= 640) {
                for (const b of document.querySelectorAll<HTMLElement>(".modal-foot .btn, .side .nav-item"))
                  if (b.offsetWidth && hit(r, b.getBoundingClientRect())) bad.push(t);
              }
            }
          }
          bad.push(...[...document.querySelectorAll<HTMLElement>(".modal, .auth-card")].filter((m) => !opaque(m)));
          within(
            document.querySelector(".side"),
            document.querySelectorAll(".side .nav-item, .side .profile-chip, .side .brand"),
          );
          within(
            document.querySelector(".right"),
            document.querySelectorAll(".right > *, .right .mcol, .right .btn, .right .seg button"),
          );
          // A right-column button label is no wider than the button ("Run again" in the light theme).
          bad.push(
            ...[...document.querySelectorAll<HTMLElement>(".right .btn, .right .seg button")].filter(textOverflows),
          );
          // Arabic: document right-to-left, section bar on the right, terminal and code left-to-right.
          if (q.get("lang") === "ar") {
            const root = document.documentElement;
            if (root.dir !== "rtl" || root.lang !== "ar") bad.push(root);
            const side = document.querySelector<HTMLElement>(".side");
            if (
              side?.offsetWidth &&
              window.innerWidth > 820 &&
              side.getBoundingClientRect().left < window.innerWidth / 2
            )
              bad.push(side);
            for (const el of document.querySelectorAll<HTMLElement>(".flow-term, .md pre"))
              if (getComputedStyle(el).direction !== "ltr") bad.push(el);
            // Timer drum digits (Grimoire): characters go left-to-right as in text, also in right-to-left languages.
            for (const roll of document.querySelectorAll<HTMLElement>(".roll > [aria-hidden]")) {
              const xs = [...roll.children].map((d) => d.getBoundingClientRect().left);
              if (xs.some((x, i) => i > 0 && x < xs[i - 1])) bad.push(roll.parentElement!);
            }
          } else if (document.documentElement.dir === "rtl") bad.push(document.documentElement);
          // Author avatar in chat entries: on every entry, next to the bubble on the line-end side (mirrored in
          // Arabic), aligned with the bubble top, within the feed; on phones no larger than 30 px.
          // Timer strip: timers stay within it; on phones, expanded, it is no taller than a third of the screen.
          if (q.get("page") === "chat") {
            const rtl = document.documentElement.dir === "rtl";
            for (const row of feed.querySelectorAll<HTMLElement>(".msg-row")) {
              const ava = row.querySelector<HTMLElement>(":scope > .msg-avatar");
              const card = row.querySelector<HTMLElement>(":scope > .msg-wrap > .msg-card");
              if (!ava || !card || !ava.offsetWidth) {
                bad.push(row);
                continue;
              }
              const a = ava.getBoundingClientRect(),
                c = card.getBoundingClientRect();
              const side = rtl ? a.right <= c.left + 1 : a.left >= c.right - 1;
              if (
                !side ||
                Math.abs(a.top - c.top) > 8 ||
                a.left < box.left - 1 ||
                a.right > box.right + 1 ||
                (window.innerWidth <= 640 && a.width > 30)
              )
                bad.push(ava);
            }
            const strip = document.querySelector<HTMLElement>(".active-tasks");
            if (strip) {
              within(strip, strip.querySelectorAll(".active-task, .active-tasks-more, .active-tasks-toggle"));
              if (window.innerWidth <= 640 && strip.offsetHeight > window.innerHeight * 0.4) bad.push(strip);
            }
          }
          // Truncated task title with a timer: the ellipsis is at the end of the title and the first letter is visible,
          // also for a Ukrainian title in the Arabic UI.
          for (const el of document.querySelectorAll<HTMLElement>(".active-task-title")) {
            const text = el.firstChild;
            if (!el.offsetWidth || !text || text.nodeType !== Node.TEXT_NODE || !text.textContent) continue;
            const r = document.createRange();
            r.setStart(text, 0);
            r.setEnd(text, 1);
            const c = r.getBoundingClientRect();
            const o = el.getBoundingClientRect();
            if (c.left < o.left - 1 || c.right > o.right + 1) bad.push(el);
          }
          document.body.dataset.layout = bad.length ? bad.map((el) => el.className || el.tagName).join("|") : "ok";
        });
      }),
    2500,
  );
}

/** A QR-like pattern for screenshots (a real code would contain a key, which the demo doesn't have). */
function demoQr(): string {
  const n = 41;
  let r = 7;
  const rnd = () => (r = (r * 1103515245 + 12345) % 2147483648) / 2147483648;
  const finder = (x: number, y: number) => {
    const fx = x < 7 ? x : x >= n - 7 ? x - (n - 7) : -1;
    const fy = y < 7 ? y : y >= n - 7 ? y - (n - 7) : -1;
    if (fx < 0 || fy < 0 || (x >= n - 7 && y >= n - 7)) return null;
    return fx === 0 || fx === 6 || fy === 0 || fy === 6 || (fx >= 2 && fx <= 4 && fy >= 2 && fy <= 4);
  };
  let cells = "";
  for (let y = 0; y < n; y++)
    for (let x = 0; x < n; x++) {
      const f = finder(x, y);
      if (f ?? rnd() < 0.5) cells += `M${x + 4} ${y + 4}h1v1h-1z`;
    }
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${n + 8} ${n + 8}"><rect width="100%" height="100%" fill="#fff"/><path d="${cells}" fill="#000"/></svg>`;
}

// For screenshots, a user click: ?proc=N is the N-th process in the chat panel, ?item=N the N-th process on the
// "Processes" tab, ?mark=N the mark dialog of the N-th chat entry, ?evt=N the N-th event on the "Planner" page.
for (const [param, selector] of [
  ["evt", ".plan-ev"],
  ["mark", ".msg-actions button[aria-label^='Позначка']"],
  ["proc", ".chat-side .side-list .side-item"],
  ["item", ".page section button.content-card"],
  ["tab", ".settings-nav button"],
]) {
  if (!q.get(param)) continue;
  const n = Number(q.get(param));
  const pick = () => {
    const items = document.querySelectorAll<HTMLElement>(selector);
    if (items[n]) items[n].click();
    else setTimeout(pick, 100);
  };
  setTimeout(pick, 300);
}

// Notes: ?search=word — type into search (shows suggestions), ?menu=N — context menu on the N-th tree row.
const later = (find: () => HTMLElement | null, act: (el: HTMLElement) => void, n = 0) => {
  const el = find();
  if (el) act(el);
  else if (n < 80) setTimeout(() => later(find, act, n + 1), 100);
};
// Selecting a topic item by click: ?pick=<step id>.
// "Add device" on the "Sync" tab: ?syncPair=1.
if (q.get("syncPair"))
  later(
    () =>
      [...document.querySelectorAll<HTMLElement>(".settings-body button")].find((b) =>
        /Додати пристрій|Add device/.test(b.textContent ?? ""),
      ) ?? null,
    (el) => el.click(),
  );
// "Access to Flow": ?accessStep=code opens "Connect a device", ?accessStep=words the waiting request.
if (q.get("accessStep"))
  later(
    () =>
      document.querySelector<HTMLElement>(
        q.get("accessStep") === "words" ? ".access-device.ask .btn.primary" : ".access > .row > .btn.primary",
      ),
    (el) => el.click(),
  );
// PC unavailable: ?syncWhy=1 clicks "Why unavailable?" right away (for the guide screenshot).
if (q.get("syncWhy"))
  later(
    () => document.querySelector<HTMLElement>(".sync-why"),
    (b) => b.click(),
  );
// Sync hosting: ?syncOpen=1 — expand firewall and "Network and certificate" (for guide screenshots).
if (q.get("syncOpen"))
  later(
    () => document.querySelector<HTMLElement>("details.sync-fold"),
    () => {
      const open = () =>
        document.querySelectorAll<HTMLDetailsElement>("details.sync-fold").forEach((d) => {
          d.open = true;
        });
      open();
      // The firewall part appears a moment later, once its commands have been loaded.
      for (const ms of [200, 600, 1200]) setTimeout(open, ms);
    },
  );
// The "Enable hosting" flow (e2e/layout-check.sh): ?syncShare=1 on an unconnected profile clicks the button,
// closes the one-time tray and autostart offer — then the layout check waits for the hosting card.
if (q.get("syncShare")) {
  later(
    () =>
      [...document.querySelectorAll<HTMLElement>(".settings-body button")].find((b) =>
        /Увімкнути роздачу|Turn on sharing/.test(b.textContent ?? ""),
      ) ?? null,
    (el) => {
      el.click();
      later(
        () =>
          [...document.querySelectorAll<HTMLElement>(".modal button")].find((b) =>
            /^(Готово|Done)$/.test(b.textContent ?? ""),
          ) ?? null,
        (done) => done.click(),
      );
    },
  );
}
if (q.get("pick"))
  later(
    () => document.querySelector<HTMLElement>(`[data-step="${q.get("pick")}"] > .step-bubble`),
    (el) => el.click(),
  );
if (q.get("search")) {
  later(
    () => document.querySelector<HTMLInputElement>(".note-search input"),
    (el) => {
      const input = el as HTMLInputElement;
      input.focus();
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, q.get("search"));
      input.dispatchEvent(new Event("input", { bubbles: true }));
    },
  );
}
if (q.get("menu")) {
  later(
    () => document.querySelectorAll<HTMLElement>(".notes-list[role=tree] .note-row")[Number(q.get("menu"))] ?? null,
    (el) => {
      const r = el.getBoundingClientRect();
      el.dispatchEvent(
        new MouseEvent("contextmenu", { bubbles: true, clientX: r.left + 60, clientY: r.top + r.height / 2 }),
      );
    },
  );
}
const typeInto = (input: HTMLInputElement, text: string) => {
  input.focus();
  Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, text);
  input.dispatchEvent(new Event("input", { bubbles: true }));
};
// ?icons=1 — icon picker; ?icons=word — plus a search. ?emoji=1 / ?emoji=word — emoji picker in chat.
const openAndType = (button: string, input: string, param: string) => {
  const v = q.get(param);
  if (!v) return;
  later(
    () => document.querySelector<HTMLElement>(button),
    (el) => {
      el.click();
      if (v !== "1")
        later(
          () => document.querySelector<HTMLElement>(input),
          (i) => typeInto(i as HTMLInputElement, v),
        );
    },
  );
};
openAndType(".note-icon-btn", ".modal input", "icons");
// ?history=1 — note version history; ?tpl=1 — new note from a template.
openAndType(".note-history-btn", "", "history");
openAndType(".notes-tpl-btn", "", "tpl");
// ?more=1 — the "More" menu: import, export, "Inbox".
openAndType(".notes-more-btn", "", "more");
openAndType(
  'button.icon-btn[aria-label="Емодзі"], button.icon-btn[aria-label="Emoji"]',
  ".emoji-picker input",
  "emoji",
);
// ?type=text — type at the end of the open note's text (shows `[[` suggestions).
if (q.get("type")) {
  later(
    () => document.querySelector<HTMLElement>(".note-body"),
    (el) => {
      el.focus();
      const sel = window.getSelection()!;
      sel.selectAllChildren(el);
      sel.collapseToEnd();
      setTimeout(() => document.execCommand("insertText", false, q.get("type")!), 300);
    },
  );
}

// Flow: ?md=N — open the N-th .md file in the projects folder root; ?open=N — expand the N-th folder.
// Flow channel menu (right click) and a new terminal via middle-click on an empty spot in the list.
if (q.get("chanmenu")) {
  later(
    () => document.querySelectorAll<HTMLElement>(".flow-channels .flow-channel")[Number(q.get("chanmenu"))] ?? null,
    (el) => {
      const r = el.getBoundingClientRect();
      el.dispatchEvent(
        new MouseEvent("contextmenu", { bubbles: true, clientX: r.left + 80, clientY: r.top + r.height / 2 }),
      );
    },
  );
}
// ?view=terminal — agent channels open as their terminal, not as a chat (the terminal screenshots).
// "Channel text" is a terminal-view button: the chat shows the conversation itself.
if (q.get("view") || q.get("chanText")) {
  const v = q.get("view") ?? "terminal";
  localStorage.setItem("flowView", JSON.stringify(Object.fromEntries(channels.map((c) => [c.id, v]))));
} else localStorage.removeItem("flowView");
// ?sesspick=1 — the channel menu's "Resume a session…" list (its second item).
if (q.get("sesspick")) {
  later(
    () => document.querySelectorAll<HTMLElement>(".flow-channels .flow-channel")[0] ?? null,
    (el) => {
      const r = el.getBoundingClientRect();
      el.dispatchEvent(
        new MouseEvent("contextmenu", { bubbles: true, clientX: r.left + 80, clientY: r.top + r.height / 2 }),
      );
      later(
        () => document.querySelectorAll<HTMLElement>(".note-menu [role=menuitem]")[1] ?? null,
        (item) => item.click(),
      );
    },
  );
}
if (q.get("term")) {
  later(
    () => document.querySelector<HTMLElement>(".flow-channels"),
    (nav) => {
      for (let i = 0; i < Number(q.get("term")); i++)
        nav.dispatchEvent(new MouseEvent("auxclick", { bubbles: true, button: 1 }));
    },
  );
}
if (q.get("open"))
  later(
    () => document.querySelectorAll<HTMLElement>(".flow-projects .flow-row")[Number(q.get("open"))] ?? null,
    (el) => el.click(),
  );
if (q.get("md"))
  later(
    () =>
      [...document.querySelectorAll<HTMLElement>(".flow-projects .flow-row")].filter((r) =>
        r.textContent?.includes(".md"),
      )[Number(q.get("md"))] ?? null,
    (el) => el.click(),
  );
// ?panel=diff|costs — "Session changes" or "Agent costs" of the selected channel.
if (q.get("panel")) {
  const title = label(q.get("panel") === "diff" ? "diff.title" : "cost.title");
  later(
    () => document.querySelector<HTMLElement>(`button[title="${title}"]`),
    (el) => el.click(),
  );
}
// ?find=text — search in agent conversations.
openAndType(`button[title^="${label("search.button")}"]`, ".modal input", "find");
// ?conv=1 — a conversation opened from search.
if (q.get("conv")) {
  later(
    () => document.querySelector<HTMLElement>(`button[title^="${label("search.button")}"]`),
    (el) => {
      el.click();
      later(
        () => document.querySelector<HTMLInputElement>(".modal input"),
        (i) => {
          typeInto(i, EN ? "order" : "замовлення");
          later(
            () => document.querySelector<HTMLElement>(".search-hits li"),
            (li) => li.click(),
          );
        },
      );
    },
  );
}
// Profile photo crop: ?avatarCrop=1 together with page=settings&tab=2 — click "Change photo";
// the system file picker is replaced by a made-up picture (mountains and sun, no people), then the real crop dialog code runs.
if (q.get("avatarCrop")) {
  const demoPhoto = async () => {
    const c = new OffscreenCanvas(1200, 800);
    const g = c.getContext("2d")!;
    const sky = g.createLinearGradient(0, 0, 0, 800);
    sky.addColorStop(0, "#5b8fd6");
    sky.addColorStop(1, "#f3c58a");
    g.fillStyle = sky;
    g.fillRect(0, 0, 1200, 800);
    g.fillStyle = "#ffe9a8";
    g.beginPath();
    g.arc(780, 330, 110, 0, Math.PI * 2);
    g.fill();
    for (const [x, h, col] of [
      [200, 420, "#3c4f6b"],
      [620, 360, "#2e3e57"],
      [1000, 460, "#26344a"],
    ] as const) {
      g.fillStyle = col;
      g.beginPath();
      g.moveTo(x - 420, 800);
      g.lineTo(x, 800 - h);
      g.lineTo(x + 420, 800);
      g.fill();
    }
    return new File([await c.convertToBlob({ type: "image/jpeg", quality: 0.9 })], "гори.jpg", { type: "image/jpeg" });
  };
  // Photo decoding and compression (here and in the real crop code, lib/avatarCrop) — counted by realWork.
  window.createImageBitmap = trackReal(window.createImageBitmap.bind(window)) as typeof window.createImageBitmap;
  const toBlob = OffscreenCanvas.prototype.convertToBlob;
  OffscreenCanvas.prototype.convertToBlob = function (this: OffscreenCanvas, o?: ImageEncodeOptions) {
    return trackReal(() => toBlob.call(this, o))();
  };
  // Reading the compressed photo (cropAvatar) is real work too: untracked, virtual time ran past the save on a busy
  // machine and the check stopped waiting before the notification (no-toast:save about once in six runs).
  const readBytes = Blob.prototype.arrayBuffer;
  Blob.prototype.arrayBuffer = function (this: Blob) {
    return trackReal(() => readBytes.call(this))();
  };
  const click = HTMLInputElement.prototype.click;
  HTMLInputElement.prototype.click = function (this: HTMLInputElement) {
    if (this.type !== "file") return click.call(this);
    realWork.stage = "photo";
    void trackReal(demoPhoto)().then((f) => {
      const dt = new DataTransfer();
      dt.items.add(f);
      this.files = dt.files;
      this.onchange?.(new Event("change"));
    });
  };
  later(
    () =>
      [...document.querySelectorAll<HTMLElement>(".settings-body button")].find(
        (b) => b.textContent === DICTS[(q.get("lang") ?? "uk") as keyof typeof DICTS]?.["set.changeAvatar"],
      ) ?? null,
    (b) => b.click(),
  );
  // ?toast=long: click "Save" right away — saving fails (see attachment_put), the dialog stays open.
  if (q.get("toast"))
    later(
      () =>
        document.querySelector(".reactEasyCrop_CropArea") &&
        document.querySelector<HTMLButtonElement>(".modal .btn.primary:not(:disabled)"),
      (b) => {
        realWork.stage = "crop";
        setTimeout(() => {
          realWork.stage = "save";
          b.click();
        }, 300);
      },
    );
}
// Profile menu: ?prof=manage — "Manage profiles", ?prof=add — the "Add profile" confirmation.
if (q.get("chanText")) {
  // The text may come from the terminal itself, so it has to be drawn first.
  const { channelText } = await import("../src/components/FlowTerminal");
  const drawn = () => channels.some((c) => channelText(c.id).trim());
  later(
    () =>
      drawn() ? document.querySelector<HTMLElement>(`.flow-head button[aria-label="${label("flow.text")}"]`) : null,
    (b) => b.click(),
  );
}
if (q.get("paste") === "table") {
  later(
    () => document.querySelector<HTMLElement>(".chat-main textarea"),
    (el) => {
      const dt = new DataTransfer();
      dt.setData("text/plain", EN ? toEn(PASTE_TSV) : PASTE_TSV);
      el.focus();
      el.dispatchEvent(new ClipboardEvent("paste", { clipboardData: dt, bubbles: true, cancelable: true }));
    },
  );
}
if (q.get("prof")) {
  later(
    () => document.querySelector<HTMLElement>(".profile-chip"),
    (chip) => {
      chip.click();
      // The last three menu items: "Add profile", "Manage profiles", "Lock".
      if (q.get("prof") === "menu") return; // menu open only
      later(
        () =>
          [...document.querySelectorAll<HTMLElement>(".popover .menu-item")].at(q.get("prof") === "add" ? -3 : -2) ??
          null,
        (b) => b.click(),
      );
    },
  );
}
