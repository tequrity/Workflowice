// App state: profile, settings, selected day and page, notifications, help.
import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { SNAPSHOT_KEY, recall, remember, restore as restoreSnapshot } from "../lib/snapshot";
import { isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { api, errorMessage, type AppInfo, type AppSettings, type ProfileMeta, type ProfilesView } from "../api";
import { asLang, dirOf, isLang, systemLang, type Lang } from "../i18n";
import { letterKey } from "../lib/letterKey";
import { rollDay, today } from "../lib/dates";
import { latestWriter } from "../lib/latestWrite";
import { applyAppearance, msToMoodChange, normalizeAppearance, resolveMode, type Appearance } from "../theme/tokens";
import type { Range } from "../lib/statsRange";
import { revsForTables, type Rev } from "../lib/sync";
import { popPage, pushPage } from "../lib/back";
import { forgetRendered } from "../lib/markdown";

export type Page = "chat" | "report" | "processes" | "planner" | "notes" | "flow" | "stats" | "settings";
export type ProcessRef = { refType: "message" | "task" | "event"; refId: number };
/** `action` — a button in the message (e.g. "Undo" after the trash); pressing it runs the action and hides the message. */
type Toast = { id: number; text: string; kind: "info" | "error"; action?: { label: string; run: () => void } };

type Ctx = {
  info: AppInfo | null;
  appSettings: AppSettings;
  updateAppSettings: (patch: Partial<AppSettings>) => Promise<void>;
  profiles: ProfilesView;
  reloadProfiles: () => Promise<ProfilesView>;
  me: ProfileMeta | null;
  setMe: (m: ProfileMeta | null) => void;
  /** Refresh the current profile's data (name, folder) without resetting the day and page. */
  updateMe: (m: ProfileMeta) => void;
  settings: Record<string, unknown>;
  setSetting: (key: string, value: unknown) => Promise<void>;
  appearance: Appearance;
  /** The theme is currently dark (taking the system theme into account). */
  dark: boolean;
  lang: Lang;
  day: string;
  setDay: (d: string) => void;
  /**
   * How many times a state snapshot was restored. A page keyed by it remounts and picks up the restored drafts;
   * otherwise a chat opened before the restore would keep an empty draft and the first keystroke would wipe the saved
   * one.
   */
  restored: number;
  /** Custom statistics period: while it is selected, the calendar on the right highlights it, a click starts a new one,
   *  and Shift+click ends it. `null` — the calendar selects a single day only. */
  range: Range | null;
  setRange: (r: Range | null) => void;
  page: Page;
  setPage: (p: Page) => void;
  /** "Back" between pages (Android): to the previous page, with no history — to the home page; false — already home. */
  pageBack: () => boolean;
  rev: Record<Rev, number>;
  bump: (...kinds: Rev[]) => void;
  toast: (text: string, kind?: Toast["kind"], action?: Toast["action"]) => void;
  dismissToast: (id: number) => void;
  fail: (e: unknown) => void;
  toasts: Toast[];
  helpOpen: boolean;
  setHelpOpen: (v: boolean | ((p: boolean) => boolean)) => void;
  openEventId: number | null;
  /** A record or event whose process to open on the Processes page (the button next to a record in chat). */
  openProcess: ProcessRef | null;
  setOpenProcess: (r: ProcessRef | null) => void;
  /** Process selected in chat (record id); null — "General": messages become new report records. */
  chatProcess: number | null;
  setChatProcess: (id: number | null) => void;
  /** Sub-item of the selected topic: subsequent messages become its details; null — the topic itself. */
  chatStep: number | null;
  setChatStep: (id: number | null) => void;
  setOpenEventId: (id: number | null) => void;
  /** A note to open on the Notes page (from search, from chat). */
  openNote: string | null;
  setOpenNote: (id: string | null) => void;
  lock: () => Promise<void>;
};

const AppContext = createContext<Ctx | null>(null);

export function useApp(): Ctx {
  const c = useContext(AppContext);
  if (!c) throw new Error("useApp outside AppProvider");
  return c;
}

const PAGE_KEY = "wf.page";
/** Home page: "Back" from it minimises the app on Android. */
export const START_PAGE: Page = "chat";
const EMPTY_PROFILES: ProfilesView = { profiles: [], lastProfile: null, unlocked: null };
const DEFAULT_APP: AppSettings = { uiLang: systemLang(), closeToTray: true, theme: "system" };

function loginPatch(s: Record<string, unknown>): Partial<AppSettings> {
  return {
    ...(s.appearance ? { theme: normalizeAppearance(s.appearance).theme } : {}),
    ...(isLang(s.lang) ? { uiLang: s.lang } : {}),
  };
}

function useSystemDark(): boolean {
  const q =
    typeof window !== "undefined" && window.matchMedia ? window.matchMedia("(prefers-color-scheme: dark)") : null;
  const [dark, setDark] = useState(q?.matches ?? false);
  useEffect(() => {
    if (!q) return;
    const on = (e: MediaQueryListEvent) => setDark(e.matches);
    q.addEventListener("change", on);
    return () => q.removeEventListener("change", on);
  }, [q]);
  return dark;
}

export function AppProvider({ children }: { children: ReactNode }) {
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [appSettings, setAppSettingsState] = useState<AppSettings>(DEFAULT_APP);
  const [profiles, setProfiles] = useState<ProfilesView>(EMPTY_PROFILES);
  const [me, setMeState] = useState<ProfileMeta | null>(null);
  const [settings, setSettings] = useState<Record<string, unknown>>({});
  const [day, setDay] = useState(today());
  const [restored, setRestored] = useState(0);
  // The app stays open past midnight (for weeks on desktop): "today" must move on to the new day.
  useEffect(() => {
    let was = today();
    const check = () => {
      const now = today();
      if (now === was) return;
      setDay((d) => rollDay(d, was, now));
      was = now;
    };
    const t = window.setInterval(check, 30_000);
    document.addEventListener("visibilitychange", check);
    return () => {
      window.clearInterval(t);
      document.removeEventListener("visibilitychange", check);
    };
  }, []);
  const [range, setRange] = useState<Range | null>(null);
  const [page, setPageState] = useState<Page>(START_PAGE);
  // Page history for "Back" on Android: navigating pushes the page we left; going back pops it.
  const pageNow = useRef<Page>(START_PAGE);
  const pageHistory = useRef<Page[]>([]);
  const showPage = useCallback((p: Page) => {
    pageNow.current = p;
    setPageState(p);
  }, []);
  const setPage = useCallback(
    (p: Page) => {
      if (p !== pageNow.current) pageHistory.current = pushPage(pageHistory.current, pageNow.current);
      showPage(p);
    },
    [showPage],
  );
  const pageBack = useCallback(() => {
    if (pageNow.current === START_PAGE) return false;
    const [prev, rest] = popPage(pageHistory.current);
    pageHistory.current = rest;
    showPage(prev ?? START_PAGE);
    return true;
  }, [showPage]);
  const [rev, setRev] = useState<Record<Rev, number>>({
    messages: 0,
    marks: 0,
    events: 0,
    attachments: 0,
    tasks: 0,
    report: 0,
    notes: 0,
    notesSearch: 0,
  });
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [helpOpen, setHelpOpen] = useState(false);
  const [openEventId, setOpenEventId] = useState<number | null>(null);
  const [openProcess, setOpenProcess] = useState<ProcessRef | null>(null);
  const [chatProcess, setChatProcessState] = useState<number | null>(null);
  const [chatStep, setChatStep] = useState<number | null>(null);
  // A different topic — the previous one's sub-item is no longer selected.
  const setChatProcess = useCallback((id: number | null) => {
    setChatProcessState(id);
    setChatStep(null);
  }, []);
  const [openNote, setOpenNote] = useState<string | null>(null);
  const toastId = useRef(0);
  const systemDark = useSystemDark();

  const dismissToast = useCallback((id: number) => setToasts((t) => t.filter((x) => x.id !== id)), []);
  const toast = useCallback(
    (text: string, kind: Toast["kind"] = "info", action?: Toast["action"]) => {
      const id = ++toastId.current;
      setToasts((t) => [...t, { id, text, kind, action }]);
      // With a button — longer: the user needs time to read and click.
      setTimeout(() => dismissToast(id), kind === "error" ? 6000 : action ? 8000 : 3200);
    },
    [dismissToast],
  );
  const fail = useCallback((e: unknown) => toast(errorMessage(e), "error"), [toast]);

  const bump = useCallback((...kinds: Rev[]) => {
    setRev((r) => {
      const n = { ...r };
      for (const k of kinds) n[k]++;
      return n;
    });
  }, []);

  const reloadProfiles = useCallback(async () => {
    const p = await api.profiles();
    setProfiles(p);
    return p;
  }, []);

  useEffect(() => {
    if (!isTauri()) return;
    api
      .appInfo()
      .then(setInfo)
      .catch(() => {});
    api
      .appSettings()
      .then(async (a) => {
        if (a.uiLang) return setAppSettingsState(a);
        // Language not chosen yet: on first launch, the system language if it is supported, otherwise English. If
        // profiles already exist (the app settings file disappeared), Ukrainian, which was the only default before
        // 0.55.0.
        const ps = await api.profiles().catch(() => null);
        const next: AppSettings = { ...a, uiLang: ps?.profiles.length ? "uk" : systemLang() };
        setAppSettingsState(next);
        await api.setAppSettings(next);
      })
      .catch(() => {});
    api
      .profiles()
      .then(setProfiles)
      .catch(() => {});
  }, []);

  // The login screen's theme and language follow the last opened profile.
  const syncLogin = useCallback((patch: Partial<AppSettings>) => {
    api
      .appSettings()
      .then((cur) => {
        const next = { ...cur, ...patch };
        if (next.theme === cur.theme && next.uiLang === cur.uiLang) return;
        return api.setAppSettings(next).then(() => setAppSettingsState(next));
      })
      .catch(() => {});
  }, []);

  const setMe = useCallback(
    (m: ProfileMeta | null, keepPage?: Page) => {
      forgetRendered();
      setMeState(m);
      setSettings({});
      setDay(today());
      pageHistory.current = [];
      restoreSnapshot(null);
      showPage(keepPage ?? START_PAGE);
      if (m)
        api
          .settings()
          .then((s) => {
            // Restart after an update: page, tab and drafts are restored as they were, once.
            const saved = s[SNAPSHOT_KEY];
            if (saved) {
              restoreSnapshot(saved);
              setRestored((n) => n + 1);
              const p = recall<Page>("page");
              if (p) showPage(p);
              void api.setSetting(SNAPSHOT_KEY, null).catch(() => {});
              delete s[SNAPSHOT_KEY];
            }
            setSettings(s);
            syncLogin(loginPatch(s));
          })
          .catch(() => {});
      api
        .profiles()
        .then(setProfiles)
        .catch(() => {});
    },
    [syncLogin, showPage],
  );

  // Reloading the window (F5) doesn't lock the profile: we return to the open session on the same page, agents don't
  // stop.
  useEffect(() => {
    if (!isTauri()) return;
    api
      .resume()
      .then((m) => {
        if (m) setMe(m, (sessionStorage.getItem(PAGE_KEY) as Page | null) ?? undefined);
      })
      .catch(() => {});
  }, [setMe]);
  useEffect(() => {
    if (me) {
      sessionStorage.setItem(PAGE_KEY, page);
      remember("page", page);
    }
  }, [me, page]);

  // Writes are queued per key, only the latest value is written (lib/latestWrite). On failure the user sees an error
  // and the saved value comes back on screen.
  const settingsRef = useRef(settings);
  useEffect(() => {
    settingsRef.current = settings;
  }, [settings]);
  const writeSetting = useMemo(() => latestWriter((k, v) => api.setSetting(k, v)), []);
  const setSetting = useCallback(
    async (key: string, value: unknown) => {
      const before = settingsRef.current[key];
      setSettings((s) => ({ ...s, [key]: value }));
      try {
        await writeSetting(key, value);
      } catch (e) {
        setSettings((s) => (s[key] === value ? { ...s, [key]: before } : s));
        fail(e);
        return;
      }
      if (key === "appearance" || key === "lang") syncLogin(loginPatch({ [key]: value }));
    },
    [syncLogin, writeSetting, fail],
  );

  const updateAppSettings = useCallback(
    async (patch: Partial<AppSettings>) => {
      const next = { ...appSettings, ...patch };
      setAppSettingsState(next);
      await api.setAppSettings(next);
    },
    [appSettings],
  );

  const lang: Lang = asLang(me && isLang(settings.lang) ? settings.lang : appSettings.uiLang);

  const appearance = useMemo(() => {
    const a = normalizeAppearance(settings.appearance);
    if (!me || !settings.appearance) a.theme = (appSettings.theme as Appearance["theme"]) || a.theme;
    return a;
  }, [settings.appearance, me, appSettings.theme]);

  // Winter Forest's "Mood by time of day": one timer to the nearest boundary (7:00 or 17:00) and a check
  // after returning to the window (laptop sleep shifts timers); applying without changes repaints nothing.
  const moodClock = useMoodClock(appearance.style === "winter" && appearance.moodAuto);
  useEffect(() => {
    applyAppearance(appearance, systemDark);
    document.documentElement.lang = lang;
    // Arabic is right-to-left; terminals and code stay left-to-right via CSS.
    document.documentElement.dir = dirOf(lang);
  }, [appearance, systemDark, lang, moodClock]);

  // The core launches Claude Code with the same theme as the app; only the UI knows the system theme.
  const dark = resolveMode(appearance.theme, systemDark) === "dark";
  useEffect(() => {
    if (me) void api.setSetting("ui_dark", dark).catch(() => {});
  }, [me, dark]);

  // F1 — help.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "F1") {
        e.preventDefault();
        if (me) setHelpOpen((v) => !v);
      }
      // Ctrl+P — note search from any page.
      // In the Flow terminal Ctrl+P belongs to the agent (previous command).
      const inTerminal = e.target instanceof Element && !!e.target.closest(".xterm");
      if ((e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && letterKey(e) === "p" && me && !inTerminal) {
        e.preventDefault();
        setPage("notes");
        bump("notesSearch");
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [me, bump, setPage]);

  // Events from the core: planner changes (reminders fired) and "Open" from a reminder popup.
  useEffect(() => {
    if (!isTauri()) return;
    const offs = [
      listen("planner-changed", () => bump("events", "marks", "messages", "tasks")),
      // Changes from other devices — re-read only what they affect.
      listen<string[]>("sync-changed", (e) => {
        const revs = revsForTables(e.payload);
        if (revs.length) bump(...revs);
      }),
      listen<{ day: string; eventId: number }>("open-event", (e) => {
        setDay(e.payload.day);
        setPage("chat");
        setOpenEventId(e.payload.eventId);
      }),
      // "Note" from a reminder (the event was created by the "Remind" button in a note).
      listen<string>("open-note", (e) => {
        setPage("notes");
        setOpenNote(e.payload);
      }),
    ];
    return () => offs.forEach((p) => p.then((off) => off()));
  }, [bump, setPage]);

  const lock = useCallback(async () => {
    await api.lock();
    setHelpOpen(false);
    setMe(null);
  }, [setMe]);

  const value: Ctx = {
    info,
    appSettings,
    updateAppSettings,
    profiles,
    reloadProfiles,
    me,
    setMe,
    updateMe: setMeState,
    settings,
    setSetting,
    appearance,
    dark,
    lang,
    day,
    setDay,
    restored,
    range,
    setRange,
    page,
    setPage,
    pageBack,
    rev,
    bump,
    toast,
    dismissToast,
    fail,
    toasts,
    helpOpen,
    setHelpOpen,
    openEventId,
    setOpenEventId,
    openProcess,
    setOpenProcess,
    chatProcess,
    setChatProcess,
    chatStep,
    setChatStep,
    openNote,
    setOpenNote,
    lock,
  };
  return <AppContext.Provider value={value}>{children}</AppContext.Provider>;
}

/** A counter that increments at the "Mood by time of day" boundaries (7:00, 17:00) and when the window becomes visible again. */
export function useMoodClock(on: boolean): number {
  const [tick, setTick] = useState(0);
  useEffect(() => {
    if (!on) return;
    const timer = window.setTimeout(() => setTick((n) => n + 1), msToMoodChange());
    const wake = () => {
      if (document.visibilityState === "visible") setTick((n) => n + 1);
    };
    document.addEventListener("visibilitychange", wake);
    return () => {
      clearTimeout(timer);
      document.removeEventListener("visibilitychange", wake);
    };
  }, [on, tick]);
  return tick;
}
