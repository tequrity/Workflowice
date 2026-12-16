// Emoji for chat, marks and notes, all with Ukrainian and English names (emojibase-data, MIT).
// The data is loaded lazily the first time the emoji picker opens.
import { useEffect, useState } from "react";

export type Emoji = { e: string; g: number; hay: string[]; label: string; labelEn: string };
export type EmojiData = { groups: string[]; list: Emoji[] };

/** Group icon on the tabs (emojibase group number; 2 is "components", not shown). */
export const GROUP_ICON: Record<number, string> = {
  0: "😀",
  1: "👋",
  3: "🐻",
  4: "🍔",
  5: "✈️",
  6: "⚽",
  7: "💡",
  8: "🔣",
  9: "🏁",
};

let cache: EmojiData | null = null;
let loading: Promise<EmojiData> | null = null;

export function loadEmoji(): Promise<EmojiData> {
  loading ??= import("./emoji.data.json").then((m) => {
    const raw = m.default as unknown as { groups: string[]; emoji: [string, number, string, string, string, number][] };
    const shown = supportedVersions(raw.emoji);
    cache = {
      groups: raw.groups,
      list: raw.emoji
        .filter((x) => shown(x[5]))
        .map(([e, g, uk, ukTags, en]) => ({
          e,
          g,
          label: uk,
          labelEn: en.split(" ").slice(0, 6).join(" "),
          hay: `${uk} ${ukTags} ${en}`
            .toLowerCase()
            .split(/[\s,:]+/)
            .filter(Boolean),
        })),
    };
    return cache;
  });
  return loading;
}

/**
 * Which Emoji versions the system font can render: emoji newer than the font show as an empty box
 * (Windows 10, older Linux). The first emoji of each version newer than 11 is checked in a hidden canvas.
 */
function supportedVersions(list: [string, ...unknown[]][]): (v: number) => boolean {
  const canvas = typeof document !== "undefined" ? document.createElement("canvas") : null;
  const ctx = canvas?.getContext("2d", { willReadFrequently: true });
  if (!ctx) return () => true;
  canvas!.width = canvas!.height = 32;
  ctx.font = '24px "Segoe UI Emoji", "Apple Color Emoji", "Noto Color Emoji", sans-serif';
  ctx.textBaseline = "top";
  const draw = (s: string) => {
    ctx.clearRect(0, 0, 32, 32);
    ctx.fillText(s, 0, 0);
    return ctx.getImageData(0, 0, 32, 32).data.join();
  };
  const tofu = draw("\u{10FFFD}");
  const base = ctx.measureText("😀").width;
  const ok = (e: string) => draw(e) !== tofu && ctx.measureText(e).width < base * 1.5;
  const firstOf = new Map<number, string>();
  for (const x of list) if ((x[5] as number) > 11 && !firstOf.has(x[5] as number)) firstOf.set(x[5] as number, x[0]);
  const bad = [...firstOf].filter(([, e]) => !ok(e)).map(([v]) => v);
  // If the font does not know a version, it does not know newer ones either.
  const limit = bad.length ? Math.min(...bad) : Infinity;
  return (v) => v < limit;
}

export function useEmoji(): EmojiData | null {
  const [data, setData] = useState<EmojiData | null>(cache);
  useEffect(() => {
    if (!data) void loadEmoji().then(setData);
  }, [data]);
  return data;
}

/** Search by word prefixes of the name and tags in Ukrainian or English; all query words must match. */
export function searchEmoji<T extends { hay: string[] }>(list: T[], q: string): T[] {
  const qs = q.toLowerCase().split(/\s+/).filter(Boolean);
  if (!qs.length) return list;
  return list.filter((x) => qs.every((w) => x.hay.some((h) => h.startsWith(w))));
}

/** Recents: the picked one goes first, no duplicates, at most `max`. */
export function pushRecent(recent: string[], e: string, max = 24): string[] {
  return [e, ...recent.filter((x) => x !== e)].slice(0, max);
}

/** Typographic symbols for marks and text where emoji are too large. */
const SYM: [string, string, string][] = [
  ["★", "зірка", "star"],
  ["☆", "зірка порожня", "star outline"],
  ["●", "коло крапка", "circle dot"],
  ["○", "коло порожнє", "circle outline"],
  ["◆", "ромб", "diamond"],
  ["◇", "ромб порожній", "diamond outline"],
  ["■", "квадрат", "square"],
  ["□", "квадрат порожній", "square outline"],
  ["▲", "трикутник вгору", "triangle up"],
  ["▼", "трикутник вниз", "triangle down"],
  ["►", "трикутник праворуч", "triangle right"],
  ["◄", "трикутник ліворуч", "triangle left"],
  ["→", "стрілка праворуч", "arrow right"],
  ["←", "стрілка ліворуч", "arrow left"],
  ["↑", "стрілка вгору", "arrow up"],
  ["↓", "стрілка вниз", "arrow down"],
  ["↔", "стрілка в обидва боки", "arrow both"],
  ["⇒", "стрілка подвійна отже", "arrow double therefore"],
  ["↻", "повтор оновити", "repeat refresh"],
  ["⤴", "стрілка вгору поворот", "arrow up turn"],
  ["✓", "галочка так", "check yes"],
  ["✔", "галочка жирна", "check heavy"],
  ["✗", "хрестик ні", "cross no"],
  ["✘", "хрестик жирний", "cross heavy"],
  ["!", "знак оклику увага", "exclamation"],
  ["?", "знак питання", "question"],
  ["‼", "подвійний оклик", "double exclamation"],
  ["⁈", "питання оклик", "question exclamation"],
  ["•", "маркер крапка", "bullet"],
  ["·", "крапка середня", "middle dot"],
  ["…", "три крапки", "ellipsis"],
  ["—", "тире", "dash"],
  ["№", "номер", "number"],
  ["§", "параграф розділ", "section"],
  ["¶", "абзац", "paragraph"],
  ["†", "хрестик примітка", "dagger"],
  ["₴", "гривня валюта гроші", "hryvnia currency money"],
  ["€", "євро валюта", "euro currency"],
  ["$", "долар валюта", "dollar currency"],
  ["£", "фунт валюта", "pound currency"],
  ["%", "відсоток", "percent"],
  ["‰", "проміле", "per mille"],
  ["°", "градус", "degree"],
  ["±", "плюс мінус", "plus minus"],
  ["×", "множення", "multiply times"],
  ["÷", "ділення", "divide"],
  ["≈", "приблизно", "approximately"],
  ["≠", "не дорівнює", "not equal"],
  ["≤", "менше або дорівнює", "less equal"],
  ["≥", "більше або дорівнює", "greater equal"],
  ["∞", "нескінченність", "infinity"],
  ["∑", "сума", "sum"],
  ["©", "копірайт", "copyright"],
  ["®", "зареєстровано", "registered"],
  ["™", "торгова марка", "trademark"],
  ["℃", "цельсій", "celsius"],
  ["♥", "серце", "heart"],
  ["♦", "бубна", "diamond suit"],
  ["♣", "трефа", "club"],
  ["♠", "піка", "spade"],
  ["☎", "телефон", "phone"],
  ["✉", "лист пошта", "envelope mail"],
  ["✎", "олівець", "pencil"],
  ["✂", "ножиці", "scissors"],
  ["⌛", "пісочний годинник", "hourglass"],
  ["⌚", "годинник", "watch"],
  ["☀", "сонце", "sun"],
  ["☁", "хмара", "cloud"],
  ["☂", "парасолька", "umbrella"],
  ["❄", "сніжинка", "snowflake"],
  ["⚑", "прапор", "flag"],
  ["⚐", "прапор порожній", "flag outline"],
  ["⚙", "шестерня налаштування", "gear settings"],
  ["⚠", "увага попередження", "warning"],
  ["⚡", "блискавка", "lightning"],
  ["♪", "нота музика", "note music"],
  ["①", "один номер", "one"],
  ["②", "два", "two"],
  ["③", "три", "three"],
  ["④", "чотири", "four"],
  ["⑤", "п'ять", "five"],
  ["Ⓐ", "літера а", "letter a"],
  ["Ⓑ", "літера б", "letter b"],
  ["ⓘ", "інформація", "info"],
  ["☐", "квадратик", "ballot box"],
  ["☑", "квадратик галочка", "ballot check"],
];
export const SYMBOLS = SYM.map(([e, uk, en]) => ({ e, uk, en, hay: `${uk} ${en}`.toLowerCase().split(/\s+/) }));
