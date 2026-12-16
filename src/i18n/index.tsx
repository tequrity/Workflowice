import { createContext, useCallback, useContext, type ReactNode } from "react";
import { ar } from "./ar";
import { bn } from "./bn";
import { de } from "./de";
import { en } from "./en";
import { es } from "./es";
import { fr } from "./fr";
import { hi } from "./hi";
import { id } from "./id";
import { ja } from "./ja";
import { ptBR } from "./pt-BR";
import { uk, type Key } from "./uk";
import { zhCN } from "./zh-CN";

/**
 * UI languages in picker order: Ukrainian and English first, then Latin-script languages by their own name, then other
 * scripts.
 */
export const LANGS = ["uk", "en", "id", "de", "es", "fr", "pt-BR", "hi", "bn", "ar", "ja", "zh-CN"] as const;
export type Lang = (typeof LANGS)[number];
export type { Key };

type LangInfo = {
  /** The language's name in itself, which is how people look for it in the list. */
  name: string;
  /** Locale for Intl: dates, times, numbers. Arabic and Bengali use digits 0-9, as in date fields and texts. */
  locale: string;
  dir: "ltr" | "rtl";
  /** First day of the week in calendars (0 is Sunday, 1 Monday, 6 Saturday). */
  firstDay: number;
};

export const LANG_INFO: Record<Lang, LangInfo> = {
  uk: { name: "Українська", locale: "uk-UA", dir: "ltr", firstDay: 1 },
  en: { name: "English", locale: "en-GB", dir: "ltr", firstDay: 1 },
  id: { name: "Bahasa Indonesia", locale: "id-ID", dir: "ltr", firstDay: 0 },
  de: { name: "Deutsch", locale: "de-DE", dir: "ltr", firstDay: 1 },
  es: { name: "Español", locale: "es", dir: "ltr", firstDay: 1 },
  fr: { name: "Français", locale: "fr-FR", dir: "ltr", firstDay: 1 },
  "pt-BR": { name: "Português (Brasil)", locale: "pt-BR", dir: "ltr", firstDay: 0 },
  hi: { name: "हिन्दी", locale: "hi-IN", dir: "ltr", firstDay: 0 },
  bn: { name: "বাংলা", locale: "bn-u-nu-latn", dir: "ltr", firstDay: 0 },
  ar: { name: "العربية", locale: "ar-u-nu-latn", dir: "rtl", firstDay: 6 },
  ja: { name: "日本語", locale: "ja-JP", dir: "ltr", firstDay: 0 },
  "zh-CN": { name: "简体中文", locale: "zh-CN", dir: "ltr", firstDay: 1 },
};

export const DICTS: Record<Lang, Record<Key, string>> = {
  uk,
  en,
  id,
  de,
  es,
  fr,
  "pt-BR": ptBR,
  hi,
  bn,
  ar,
  ja,
  "zh-CN": zhCN,
};

export function isLang(v: unknown): v is Lang {
  return typeof v === "string" && (LANGS as readonly string[]).includes(v);
}

/** Language from any value (setting, URL parameter): unknown falls back to English. */
export function asLang(v: unknown): Lang {
  return isLang(v) ? v : "en";
}

/** Intl locale for the UI language. */
export const localeOf = (lang: string): string => LANG_INFO[asLang(lang)].locale;
/** First day of the week for the UI language (0 - Sunday). */
export const weekStart = (lang: string): number => LANG_INFO[asLang(lang)].firstDay;
export const dirOf = (lang: string): "ltr" | "rtl" => LANG_INFO[asLang(lang)].dir;

/**
 * The system language (navigator.languages) if it is supported: exact match, then by the primary subtag (`pt-PT` ->
 * `pt-BR`, `zh-Hans-CN`/`zh-SG` -> `zh-CN`, `de-AT` -> `de`); `null` if nothing matched.
 */
export function detectLang(prefs: readonly string[]): Lang | null {
  for (const raw of prefs) {
    const tag = raw.replace("_", "-");
    const exact = LANGS.find((l) => l.toLowerCase() === tag.toLowerCase());
    if (exact) return exact;
    const base = tag.split("-")[0].toLowerCase();
    if (base === "zh") {
      // Traditional Chinese (Taiwan, Hong Kong) must not fall back to Simplified.
      if (/-(hant|tw|hk|mo)\b/i.test(tag)) continue;
      return "zh-CN";
    }
    const byBase = LANGS.find((l) => l.split("-")[0] === base);
    if (byBase) return byBase;
  }
  return null;
}

/** Language until the user chooses one: the system's if it is supported, otherwise English. */
export function systemLang(): Lang {
  if (typeof navigator === "undefined") return "en";
  return detectLang(navigator.languages?.length ? navigator.languages : [navigator.language ?? ""]) ?? "en";
}

/**
 * A technical value (fingerprint, address, keys) wrapped in a "first strong isolate" (FSI...PDI), so that right-to-left
 * text doesn't reorder its parts. The characters are invisible and change nothing in left-to-right text.
 */
export const isolate = (s: string): string => `\u2068${s}\u2069`;

/** Missing keys in a language's dictionary fall back to English (more widely understood); English falls back to Ukrainian. */
export function translate(lang: Lang, key: Key, vars?: Record<string, string | number>): string {
  let s: string = DICTS[lang]?.[key] ?? (lang === "uk" ? undefined : en[key]) ?? uk[key] ?? key;
  if (vars) for (const [k, v] of Object.entries(vars)) s = s.split(`{${k}}`).join(String(v));
  return s;
}

const Ctx = createContext<Lang>("uk");

export function I18nProvider({ lang, children }: { lang: Lang; children: ReactNode }) {
  return <Ctx.Provider value={lang}>{children}</Ctx.Provider>;
}

export function useLang(): Lang {
  return useContext(Ctx);
}

export function useT() {
  const lang = useContext(Ctx);
  return useCallback((key: Key, vars?: Record<string, string | number>) => translate(lang, key, vars), [lang]);
}
