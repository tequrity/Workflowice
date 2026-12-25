// Screenshots for README.md and the guides, taken from the demo with made-up data by e2e/screenshots.sh.
// Usage: node e2e/screenshots.mjs <demo URL> <chrome>; ONLY="chat notes-history" takes only these.
import { chromium } from "playwright-core";
import { mkdirSync } from "node:fs";

const [BASE, CHROME] = process.argv.slice(2);
if (!BASE || !CHROME) {
  console.error("node e2e/screenshots.mjs <demo URL> <chrome>");
  process.exit(2);
}
const ONLY = process.env.ONLY?.split(/\s+/).filter(Boolean);

// Name, demo parameters, window width and height. The Ukrainian guides show the Ukrainian interface (docs/img/uk), the
// guides in all other languages the English one (docs/img).
const GUIDES = [
  ["chat-subtopics", "page=chat&pick=12", 1440, 900],
  ["overnight", "page=chat&overnight=1", 1440, 900],
  ["report-tree", "page=report&tree=1", 1440, 900],
  ["flow", "page=flow&open=2", 1440, 900],
  ["flow-agent-theme", "page=flow&chan=1&agentDark=1&view=terminal", 1440, 900],
  ["flow-chat", "page=flow&chan=1", 1440, 900],
  ["flow-chat-waiting", "page=flow&theme=dark&chan=2", 1440, 900],
  ["flow-channel-menu", "page=flow&chanmenu=1", 1440, 900],
  ["flow-session-menu", "page=flow&sesspick=1", 1440, 900],
  ["flow-terminal", "page=flow&theme=dark&term=1", 1440, 900],
  ["flow-diff", "page=flow&panel=diff", 1440, 900],
  ["flow-costs", "page=flow&theme=dark&panel=costs", 1440, 900],
  ["flow-search", "page=flow&find=замовлення", 1440, 900],
  ["flow-conversation", "page=flow&theme=dark&conv=1", 1440, 900],
  ["flow-local", "page=flow&local=1&chan=6", 1440, 900],
  ["flow-remote", "page=flow&remote=1&rview=shop", 1440, 900],
  ["phone-flow", "page=flow&ua=android&remote=1&rch=shop&rview=chat", 390, 844],
  ["settings-access", "page=settings&tab=7&access=live", 1440, 900],
  ["settings-access-words", "page=settings&tab=7&access=ask&accessStep=words", 1440, 900],
  ["settings-local", "page=settings&tab=9&local=1", 1440, 900],
  ["settings-local-sync", "page=settings&tab=9&local=1&peers=1&peerCode=1", 1440, 1620],
  ["notes-history", "page=notes&note=n2&history=1", 1440, 900],
  ["notes-templates", "page=notes&note=n2&theme=dark&tpl=1", 1440, 900],
  ["notes-import", "page=notes&note=n2&more=1", 1440, 900],
  ["stats-light", "page=stats&style=cyber&theme=light", 1440, 900],
  ["stats-agents", "page=stats&statsView=agents", 1440, 900],
  ["stats-day", "page=stats&statsPeriod=day&clock=18:05", 1440, 900],
  ["settings-avatar-crop", "page=settings&tab=2&avatarCrop=1", 1440, 900],
  ["settings-sync", "page=settings&tab=4", 1440, 900],
  ["settings-sync-pair", "page=settings&tab=4&syncPair=1&theme=dark", 1440, 900],
  ["settings-sync-hub", "page=settings&tab=4&hub=1", 1440, 960],
  ["settings-sync-hub-network", "page=settings&tab=4&hub=1&syncOpen=1&theme=dark", 1440, 1800],
  ["settings-sync-pc-offline", "page=settings&tab=3&syncSource=pc&syncState=offline&syncWhy=1&ua=android", 390, 1100],
  ["settings-sync-copied", "page=settings&tab=4&syncCopied=1", 1440, 900],
  ["data-older", "problem=older", 1100, 720],
  ["settings-notifications", "page=settings&tab=10", 1440, 900],
  ["settings-about-update", "page=settings&tab=12&upd=1", 1100, 900],
  ["reminder-long", "x=1#/reminder/reminder-long-5-1", 360, 168],
];
// These are only in the Ukrainian guides.
const UK_ONLY = new Set([
  "flow",
  "flow-agent-theme",
  "flow-conversation",
  "settings-notifications",
  "settings-sync",
  "settings-sync-pair",
  "settings-sync-hub-network",
  "stats-agents",
  "stats-light",
]);
const README = [
  ["chat", "page=chat&proc=3", 1440, 900],
  ["chat-dark", "page=chat&proc=3&theme=dark", 1440, 900],
  ["report", "page=report&details=1", 1440, 900],
  ["planner", "page=planner", 1440, 900],
  ["notes", "page=notes&note=n3", 1440, 900],
  ["stats", "page=stats&statsPeriod=day&theme=dark&clock=18:05", 1440, 900],
  ["flow", "page=flow&theme=dark", 1440, 900],
  ["processes", "page=processes&item=4", 1440, 900],
  ["style-diesel", "page=chat&style=diesel&theme=dark", 1440, 900],
  ["style-glass", "page=notes&note=n8&style=glass&theme=dark", 1440, 900],
  ["style-grimoire", "page=planner&style=grimoire&theme=dark", 1440, 900],
  ["style-winter", "page=chat&style=winter&theme=light&mood=frost", 1440, 900],
  ["style-matrix", "page=stats&statsPeriod=day&style=matrix&theme=dark&clock=18:05", 1440, 900],
  ["style-cyber", "page=flow&style=cyber&theme=light", 1440, 900],
  ["style-hunter", "page=chat&nav=wide&style=hunter&theme=dark", 1440, 900],
  ["style-hunter-light", "page=planner&view=week&style=hunter&theme=light", 1440, 900],
];
const PHONE = [
  ["phone-chat", "page=chat&side=0", 390, 844],
  ["phone-flow", "page=flow&remote=1&rch=shop&rview=chat", 390, 844],
  ["phone-report", "page=report&theme=dark", 390, 844],
  ["phone-planner", "page=planner", 390, 844],
  ["phone-notes", "page=notes&theme=dark", 390, 844],
];
// The Android user agent gives the phone's pages: its Flow, and the sections under "More".
const ANDROID =
  "Mozilla/5.0 (Linux; Android 15) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Mobile Safari/537.36";

const browser = await chromium.launch({ executablePath: CHROME, args: ["--font-render-hinting=none"] });
let failed = 0;

async function take(dir, list, lang, locale, options = {}) {
  mkdirSync(dir, { recursive: true });
  for (const [name, params, width, height] of list) {
    if (ONLY && !ONLY.includes(name)) continue;
    const ctx = await browser.newContext({ viewport: { width, height }, locale, ...options });
    const page = await ctx.newPage();
    page.on("pageerror", (e) => {
      failed++;
      console.error(`  ✗ ${name}: ${e.message}`);
    });
    // The page clock is fixed, so that the made-up day looks the same whenever the pictures are taken.
    const clock = /clock=|^x=1/.test(params) ? "" : "&clock=12:20";
    const [query, hash = ""] = params.split("#");
    await page.goto(`${BASE}?lang=${lang}&${query}${clock}${hash && `#${hash}`}`);
    await page.evaluate(() => document.fonts.ready);
    // The demo clicks through to the requested state step by step; then wait for transitions to end.
    await page.waitForTimeout(3500);
    // Demon Hunter opens with its name across the window; wait until it is gone.
    if (params.includes("style=hunter")) {
      await page.waitForSelector(".dh-triumph", { state: "attached", timeout: 3000 }).catch(() => {});
      await page.waitForSelector(".dh-triumph", { state: "detached" });
    }
    await page.screenshot({ path: `${dir}/${name}.png` });
    console.log(`  ✓ ${dir}/${name}.png`);
    await ctx.close();
  }
}

await take("docs/img/uk", GUIDES, "uk", "uk-UA");
const common = GUIDES.filter(([name]) => !UK_ONLY.has(name)).map(([name, params, ...size]) => [
  name,
  params.replace("замовлення", "order"),
  ...size,
]);
await take("docs/img", common, "en", "en-GB");
await take("docs/img/readme", README, "en", "en-GB");
await take("docs/img/readme", PHONE, "en", "en-GB", { deviceScaleFactor: 2, userAgent: ANDROID });
await browser.close();
process.exit(failed ? 1 : 0);
