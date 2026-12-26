// Layout check of the remote Flow pages (?remote=…&layout=1, e2e/layout-check.sh). `rview` opens a part of the page by
// clicks, as a person would; `rfs` is the size of the text, for people who enlarge it in the system settings.
//   phone (&ua=android): chat, term, files, git, menu, pcs, chans, more, add, hand, words (with ?remote=confirm, chat is
//   the locked screen);  PC: shop, term, off, here, add, words.
const q = new URLSearchParams(location.search);
const all = (s: string) => [...document.querySelectorAll<HTMLElement>(s)];
const pause = (ms: number) => new Promise((r) => setTimeout(r, ms));

async function find(s: string, n = 0): Promise<HTMLElement> {
  for (let i = 0; i < 60; i++) {
    const el = all(s).at(n);
    if (el) return el;
    await pause(100);
  }
  throw new Error(`nothing matches ${s}`);
}
const click = async (s: string, n = 0) => (await find(s, n)).click();

/** Type an address and a code by hand, as far as the words to compare. */
async function typed(): Promise<void> {
  const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;
  for (const [i, value] of ["192.168.1.20:40000", "ABCD-EFGH-JK"].entries()) {
    const field = await find(".pair-form input", i);
    set.call(field, value);
    field.dispatchEvent(new Event("input", { bubbles: true }));
  }
  await pause(50);
  await click(".pair-form .btn.primary");
  await find(".pair-words");
}
/** To the page for adding a computer; the phone's camera never opens here. */
const addOnPhone = async () => {
  window.WfScan = { start: () => {} };
  await click(".pcbtn");
  await click(".sheet .mi", -1);
  await find(".pair-camera");
  // The camera opens by itself a moment later.
  await pause(300);
};
const byHand = async () => {
  await addOnPhone();
  await click(".pair .btn.pair-wide", -1);
  await find(".pair-form");
};

const PHONE: Record<string, () => Promise<void>> = {
  chat: async () => {},
  term: () => click(".remote-phone > .topbar .icon-btn", 1),
  files: async () => {
    await click(".remote-phone > .topbar .icon-btn", 2);
    await click(".seg3 button", 1);
  },
  git: async () => {
    await click(".remote-phone > .topbar .icon-btn", 2);
    await click(".seg3 button", 2);
  },
  menu: () => click(".remote-phone > .topbar .icon-btn", -1),
  pcs: () => click(".pcbtn"),
  chans: () => click(".sbtn"),
  more: () => click(".side .nav-item[aria-haspopup]"),
  add: addOnPhone,
  hand: byHand,
  words: async () => {
    await byHand();
    await typed();
  },
};
const PC: Record<string, () => Promise<void>> = {
  here: async () => {},
  shop: () => click(".flow-channel.rem", 1),
  term: async () => {
    await click(".flow-channel.rem", 1);
    await click(".pcframe .flow-view button", 1);
  },
  off: () => click(".grp.rem .grp-name", -1),
  add: () => click(".add-computer"),
  words: async () => {
    await click(".add-computer");
    await typed();
  },
};

/** Whether `el` can be scrolled into view sideways: then it may stand beyond the edge. */
function scrolls(el: HTMLElement): boolean {
  for (let x = el.parentElement; x; x = x.parentElement)
    if (/auto|scroll/.test(getComputedStyle(x).overflowX) && x.scrollWidth > x.clientWidth + 1) return true;
  return false;
}
const what = (el: HTMLElement) => `${el.className || el.tagName}:${(el.textContent ?? "").trim().slice(0, 24)}`;

function problems(phone: boolean): string[] {
  const bad: string[] = [];
  const page = document.querySelector<HTMLElement>(phone ? ".remote-phone" : ".flow-channels");
  if (!page) return ["no page"];
  if (document.documentElement.scrollWidth > innerWidth + 1) bad.push("the page scrolls sideways");
  const areas = phone ? ".remote-phone, .modal.sheet, .side" : ".flow-channels, .framewrap, .right, .modal";
  for (const area of all(areas))
    for (const el of area.querySelectorAll<HTMLElement>("button, p, h1, h2, small, b, textarea, .input, li")) {
      const r = el.getBoundingClientRect();
      // The close button of a sheet is there for screen readers only.
      if (!r.width || !r.height || el.closest(".xterm, .sr-only, .sheet [data-close]")) continue;
      if ((r.left < -1 || r.right > innerWidth + 1) && !scrolls(el)) bad.push(`outside ${what(el)}`);
      if (el.tagName !== "BUTTON") continue;
      if (el.scrollWidth > el.clientWidth + 2 && getComputedStyle(el).textOverflow !== "ellipsis")
        bad.push(`cut ${what(el)}`);
      // Android's smallest comfortable target.
      if (phone && (r.height < 47.5 || r.width < 43.5))
        bad.push(`small ${Math.round(r.width)}x${Math.round(r.height)} ${what(el)}`);
    }
  // The terminal finds its size at once; asking again and again means that it jumps.
  const sizes = ((window as { remoteSizes?: string[] }).remoteSizes ?? []).filter((s, i, a) => s !== a[i - 1]);
  if (sizes.length > 3) bad.push(`the terminal jumps: ${sizes.join(" ")}`);
  // Only the open channel is filled.
  const filled = all(".strip button:not(.sbtn)").filter((b) => {
    const s = getComputedStyle(b);
    return s.backgroundColor !== "rgba(0, 0, 0, 0)" || s.borderImageSource !== "none";
  });
  if (filled.some((b) => b.getAttribute("aria-current") !== "true")) bad.push("a channel that isn't open is filled");
  if (phone) {
    // The answers and the field are above the section bar, not under it.
    const dock = document.querySelector(".remote-dock")?.getBoundingClientRect();
    const bar = document.querySelector(".side")?.getBoundingClientRect();
    if (dock && bar && bar.height && dock.bottom > bar.top + 1) bad.push("the dock is under the section bar");
    // Something of the conversation stays visible above them.
    const feed = document.querySelector<HTMLElement>(".flow-chat-feed");
    if (feed && feed.clientHeight < 90) bad.push(`the conversation is ${feed.clientHeight} px high`);
  }
  return bad;
}

const phone = q.get("ua") === "android";

/** Open what `rview` names; also for the pictures of the guides. */
export async function openRemoteView(): Promise<void> {
  await find(phone ? ".remote-phone .topbar" : ".flow-channel.rem");
  await (phone ? PHONE : PC)[q.get("rview") ?? (phone ? "chat" : "here")]();
}

export async function remoteLayout(): Promise<void> {
  try {
    if (q.get("rfs")) document.documentElement.style.fontSize = q.get("rfs")!;
    await openRemoteView();
    await document.fonts.ready;
    await pause(q.get("rlag") ? 2500 : 900);
    document.getAnimations().forEach((a) => {
      try {
        a.finish();
      } catch {
        a.cancel(); // endless ones cannot be finished
      }
    });
    document.body.dataset.layout = problems(phone).join("|").replace(/"/g, "'") || "ok";
  } catch (e) {
    document.body.dataset.layout = `error: ${(e as Error).message}`;
  }
}
