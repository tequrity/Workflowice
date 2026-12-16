// Icons for notes and tags: a curated set with Ukrainian names (always at hand) and the full Lucide and Tabler sets
// (loaded on demand: when the icon picker opens or an icon outside the curated set shows up).
// Identifier: the Lucide name as is (`wallet`) or `tabler:name`.
import { useEffect, useSyncExternalStore } from "react";
import { UK_WORDS } from "./dict.data";
import { FEATURED } from "./featured.data";
import type { IconNode } from "./types";

export type Pack = "featured" | "lucide" | "tabler";
export type IconEntry = {
  id: string;
  pack: Pack;
  name: string;
  hay: string[];
  nodes: IconNode[];
  uk?: string;
  en?: string;
};

export const isIconId = (s: string) => /^(tabler:)?[a-z0-9-]+$/.test(s);

const words = (s: string) =>
  s
    .toLowerCase()
    .split(/[\s-]+/)
    .filter(Boolean);
const entry = (
  pack: Pack,
  id: string,
  name: string,
  tags: string,
  nodes: IconNode[],
  uk?: string,
  en?: string,
): IconEntry => ({
  id,
  pack,
  name,
  nodes,
  uk,
  en,
  hay: [...new Set([name, ...words(name), ...words(tags), ...(uk ? words(uk) : [])])],
});

export const FEATURED_ICONS: IconEntry[] = FEATURED.map((f) =>
  entry("featured", f.name, f.name, f.en, f.nodes, f.uk, f.en),
);
const byId = new Map<string, IconEntry>(FEATURED_ICONS.map((e) => [e.id, e]));
const packs: Record<"lucide" | "tabler", IconEntry[]> = { lucide: [], tabler: [] };

let version = 0;
let loading: Promise<void> | null = null;
const listeners = new Set<() => void>();
const subscribe = (f: () => void) => {
  listeners.add(f);
  return () => {
    listeners.delete(f);
  };
};

/** Load the full sets (once). */
export function loadPacks(): Promise<void> {
  loading ??= Promise.all([import("./lucide.json"), import("./tabler.json")]).then(([l, t]) => {
    type Raw = { icons: [string, string, IconNode[]][] };
    packs.lucide = (l.default as unknown as Raw).icons.map(([n, tags, nodes]) => entry("lucide", n, n, tags, nodes));
    packs.tabler = (t.default as unknown as Raw).icons.map(([n, tags, nodes]) =>
      entry("tabler", `tabler:${n}`, n, tags, nodes),
    );
    for (const e of [...packs.lucide, ...packs.tabler]) if (!byId.has(e.id)) byId.set(e.id, e);
    version++;
    listeners.forEach((f) => f());
  });
  return loading;
}

/** A set's list (full sets are empty until loadPacks is called). */
export const packList = (pack: Pack): IconEntry[] => (pack === "featured" ? FEATURED_ICONS : packs[pack]);
export const iconEntry = (id: string) => byId.get(id);

/** SVG nodes of an icon; if it isn't in memory yet, loads the sets and re-renders. */
export function useIcon(id: string): IconEntry | undefined {
  useSyncExternalStore(subscribe, () => version);
  const e = byId.get(id);
  useEffect(() => {
    if (!e && isIconId(id)) void loadPacks();
  }, [e, id]);
  return e;
}

/** A set's list for the picker (after loadPacks). */
export function useIconList(pack: Pack): IconEntry[] {
  useSyncExternalStore(subscribe, () => version);
  useEffect(() => {
    if (pack !== "featured") void loadPacks();
  }, [pack]);
  return packList(pack);
}

/** English words matching a Ukrainian word (by word prefix): "гро" → money, cash… */
export function expandWord(w: string): string[] {
  if (!/[а-яіїєґ']/i.test(w)) return [w];
  const out = new Set<string>();
  for (const [uk, en] of Object.entries(UK_WORDS)) if (uk.startsWith(w)) en.forEach((x) => out.add(x));
  return [...out];
}

/** Whether an icon matches a query: every query word (or its translation) is the start of some word in the name or tags. */
export function matches(e: IconEntry, query: string[][]): boolean {
  return query.every((alts) => alts.some((a) => e.hay.some((h) => h.startsWith(a))));
}

/** Search: name matches first, then tag matches. */
export function searchIcons(list: IconEntry[], q: string): IconEntry[] {
  const qs = words(q);
  if (!qs.length) return list;
  // A Ukrainian word is searched both as is (the curated set has Ukrainian names) and via its translation.
  const query = qs.map((w) => [...new Set([w, ...expandWord(w)])]);
  const found = list.filter((e) => matches(e, query));
  const inName = (e: IconEntry) =>
    query.every((alts) => alts.some((a) => e.name.includes(a) || (e.uk ?? "").includes(a)));
  return [...found.filter(inName), ...found.filter((e) => !inName(e))];
}
