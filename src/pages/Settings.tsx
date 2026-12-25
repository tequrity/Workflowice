// Settings page.
import { MIN_PASSWORD, pwProblem } from "../lib/password";
import {
  disable as autostartOff,
  enable as autostartOn,
  isEnabled as autostartIsOn,
} from "@tauri-apps/plugin-autostart";
import { OPEN_SECTION, recall, remember } from "../lib/snapshot";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { useEffect, useState, type ReactNode } from "react";
import { api, errorCode, errorMessage } from "../api";
import { AccessSettings } from "../components/AccessSettings";
import { AgentsSettings, ClaudeDirSettings, FlowLogsSettings } from "../components/AgentsSettings";
import { LocalAgentSettings } from "../components/LocalAgentSettings";
import { LocalSyncSettings } from "../components/LocalSyncSettings";
import { DataFolder } from "../components/DataFolder";
import { SnippetsSettings } from "../components/SnippetsSettings";
import { PricesSettings } from "../components/PricesSettings";
import { SETTINGS_TAB_KEY } from "../lib/flow";
import { onSettingsTab } from "../lib/remoteAccess";
import { NotesStorage } from "../components/NotesStorage";
import { SyncSettings } from "../components/SyncSettings";
import { Icon, type IconName } from "../components/Icon";
import { Avatar, Field, Segmented, Toggle } from "../components/ui";
import { localeOf, useT, type Key } from "../i18n";
import { LangSelect } from "../components/LangSelect";
import { TopBar, useReportTabName } from "../layout/Shell";
import { today } from "../lib/dates";
import { playSound, soundSetting, SOUND_PRESETS, type SoundRole } from "../lib/sounds";
import { isAndroid, useNarrow } from "../lib/platform";
import { enableFingerprint, fingerprintOn, forgetFingerprint } from "../lib/fingerprint";
import { FingerprintSetting } from "../components/FingerprintSetting";
import { AppUpdate } from "../components/AppUpdate";
import { AvatarCropper } from "../components/AvatarCropper";
import { useApp } from "../state/app";
import {
  ACCENTS,
  STYLES,
  STYLE_ACCENTS,
  STYLE_KNOBS,
  switchStyle,
  THEMED,
  WINTER_MOODS,
  hslToHex,
  winterMood,
  type Appearance,
  type CursorStyle,
  type StyleId,
  type ThemeMode,
  type WinterMood,
} from "../theme/tokens";

type Tab =
  | "appearance"
  | "language"
  | "profile"
  | "storage"
  | "sync"
  | "notes"
  | "flow"
  | "access"
  | "agents"
  | "local"
  | "sounds"
  | "system"
  | "about";
/** Settings sections for this device: Android has no Flow, agents, data folder or autostart;
 * profile and sync only with an unlocked profile. */
export function tabsFor(android: boolean, signedIn: boolean) {
  const phoneless = new Set<Tab>(["storage", "flow", "access", "agents", "local", "system"]);
  return TABS.filter((x) => !(android && phoneless.has(x.id)) && ((x.id !== "profile" && x.id !== "sync") || signedIn));
}

const TABS: { id: Tab; icon: IconName; label: Key }[] = [
  { id: "appearance", icon: "palette", label: "set.appearance" },
  { id: "language", icon: "globe", label: "set.language" },
  { id: "profile", icon: "user", label: "set.profile" },
  { id: "storage", icon: "folder", label: "set.storage" },
  { id: "sync", icon: "sync", label: "sync.title" },
  { id: "notes", icon: "notes", label: "set.notes" },
  { id: "flow", icon: "terminal", label: "set.flow" },
  { id: "access", icon: "lock", label: "access.nav" },
  { id: "agents", icon: "users", label: "set.agents" },
  { id: "local", icon: "code", label: "set.local" },
  { id: "sounds", icon: "bell", label: "set.notifications" },
  { id: "system", icon: "settings", label: "set.system" },
  { id: "about", icon: "info", label: "set.about" },
];

/** The section another page asked for; asked once. */
function takeWantedTab(): Tab | null {
  const w = sessionStorage.getItem(SETTINGS_TAB_KEY) as Tab | null;
  sessionStorage.removeItem(SETTINGS_TAB_KEY);
  return w && TABS.some((x) => x.id === w) ? w : null;
}

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="raised stack" style={{ padding: "18px 20px", gap: 16 }}>
      <h2>{title}</h2>
      {children}
    </section>
  );
}

function Slider({
  label,
  value,
  min,
  max,
  step,
  onChange,
  format,
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  onChange: (v: number) => void;
  format?: (v: number) => string;
}) {
  return (
    <label className="field">
      <span className="row">
        <span className="grow">{label}</span>
        <span className="muted tabular">{format ? format(value) : value}</span>
      </span>
      <input
        className="range"
        type="range"
        min={min}
        max={max}
        step={step}
        value={value}
        onChange={(e) => onChange(Number(e.target.value))}
      />
    </label>
  );
}

/** Theme style thumbnail: its own palette, independent of the current style. */
const THEMED_PREVIEW: Partial<Record<StyleId, { bg: string; panel: string; a: string; b: string }>> = {
  cyber: { bg: "#0a1016", panel: "#060b0f", a: "#00e5ff", b: "#ff8a00" },
  diesel: { bg: "#cfcdc8", panel: "#1c1c1e", a: "#ff2d55", b: "#ffb020" },
  matrix: { bg: "#000301", panel: "#04110a", a: "#00e060", b: "#d4ff3d" },
  glass: { bg: "#2a2c30", panel: "#3a3d42", a: "#e9edf2", b: "#8ab4ff" },
  cathedral: { bg: "#0b0d11", panel: "#171b22", a: "#e0182a", b: "#c9b07a" },
  heraldic: { bg: "#0a0d15", panel: "#111726", a: "#c9a75f", b: "#ede5d4" },
  grimoire: { bg: "#07060b", panel: "#120d19", a: "#a678ff", b: "#d6d2e0" },
  citadel: { bg: "#050c15", panel: "#0c1c2b", a: "#5fe3d4", b: "#a891ff" },
  winter: { bg: "#14233a", panel: "#0c121e", a: "#e8edf2", b: "#9fb4c6" },
  hunter: { bg: "#2c1d10", panel: "#120d0a", a: "#c4261a", b: "#f0b878" },
};

function StylePreview({
  id,
  label,
  active,
  onClick,
}: {
  id: StyleId;
  label: string;
  active: boolean;
  onClick: () => void;
}) {
  const th = THEMED_PREVIEW[id];
  if (th) {
    return (
      <button
        type="button"
        onClick={onClick}
        aria-pressed={active}
        className="content-card"
        style={{
          padding: 10,
          cursor: "pointer",
          border: active ? "2px solid var(--accent)" : "2px solid transparent",
          textAlign: "start",
          width: 150,
        }}
      >
        <div
          style={{
            display: "flex",
            gap: 6,
            marginBottom: 8,
            padding: 6,
            background: th.bg,
            borderRadius: 3,
            backgroundImage: `linear-gradient(${th.a}14 1px, transparent 1px), linear-gradient(90deg, ${th.a}14 1px, transparent 1px)`,
            backgroundSize: "8px 8px",
          }}
        >
          <span style={{ width: 22, height: 38, background: th.panel, boxShadow: `inset 0 0 0 1px ${th.a}66` }} />
          <span style={{ flex: 1, display: "flex", flexDirection: "column", gap: 5 }}>
            <span
              style={{
                height: 12,
                background: th.panel,
                boxShadow: `inset 0 0 0 1px ${th.a}66, inset 3px 0 0 ${th.a}`,
              }}
            />
            <span
              style={{
                height: 12,
                width: "70%",
                alignSelf: "flex-end",
                background: th.a,
                boxShadow: `0 0 8px ${th.a}`,
                clipPath: "polygon(5px 0,100% 0,100% calc(100% - 5px),calc(100% - 5px) 100%,0 100%,0 5px)",
              }}
            />
            <span style={{ height: 3, width: "40%", background: th.b }} />
          </span>
        </div>
        <b className="small">{label}</b>
      </button>
    );
  }
  const shadow = id === "c" ? "none" : "var(--sh-out-sm)";
  return (
    <button
      type="button"
      onClick={onClick}
      aria-pressed={active}
      className="content-card"
      style={{
        padding: 10,
        cursor: "pointer",
        border: active ? "2px solid var(--accent)" : "2px solid transparent",
        textAlign: "start",
        width: 150,
      }}
    >
      <div style={{ display: "flex", gap: 6, marginBottom: 8 }}>
        <span
          style={{
            width: 28,
            height: 50,
            borderRadius: id === "b" ? 6 : 9,
            boxShadow: shadow,
            background: "var(--base)",
            border: id === "c" ? "1px solid var(--line)" : undefined,
          }}
        />
        <span style={{ flex: 1, display: "flex", flexDirection: "column", gap: 5 }}>
          <span
            style={{
              height: 14,
              borderRadius: id === "b" ? 4 : 7,
              background: id === "c" ? "var(--card)" : "var(--base)",
              boxShadow: shadow,
              border: id === "c" ? "1px solid var(--line)" : undefined,
            }}
          />
          <span
            style={{
              height: 14,
              width: "70%",
              alignSelf: "flex-end",
              borderRadius: id === "b" ? 4 : 7,
              background: "var(--accent)",
              boxShadow: id === "b" ? "0 0 10px -2px var(--accent)" : shadow,
            }}
          />
        </span>
      </div>
      <b className="small">{label}</b>
    </button>
  );
}

function SoundPicker({
  label,
  value,
  role,
  onChange,
}: {
  label: string;
  value: string;
  role: SoundRole;
  onChange: (v: string) => void;
}) {
  const t = useT();
  const { settings, fail } = useApp();
  const volume = typeof settings.volume === "number" ? settings.volume : 0.7;
  const isCustom = value.startsWith("custom:");
  const pickCustom = () => {
    const input = document.createElement("input");
    input.type = "file";
    input.accept = "audio/*";
    input.onchange = async () => {
      const f = input.files?.[0];
      if (!f) return;
      try {
        const a = await api.putFile(new Uint8Array(await f.arrayBuffer()), {
          name: f.name,
          mime: f.type || "audio/mpeg",
          kind: "sound",
          day: today(),
        });
        onChange(`custom:${a.id}`);
      } catch (e) {
        fail(e);
      }
    };
    input.click();
  };
  return (
    <Field label={label}>
      <div className="row wrap">
        <select
          className="select"
          style={{ width: 220 }}
          value={isCustom ? "custom" : value}
          onChange={(e) => (e.target.value === "custom" ? pickCustom() : onChange(e.target.value))}
        >
          {SOUND_PRESETS.map((s) => (
            <option key={s} value={s}>
              {t(`set.sound.${s}` as Key)}
            </option>
          ))}
          {isCustom && <option value="custom">{t("set.sound.custom")}</option>}
          <option value="custom" disabled={isCustom}>
            {t("set.customSound")}
          </option>
        </select>
        <button type="button" className="btn sm" onClick={() => playSound(value, volume, role)}>
          {t("set.test")}
        </button>
      </div>
    </Field>
  );
}

export default function Settings() {
  const t = useT();
  const {
    appearance,
    settings,
    setSetting,
    lang,
    me,
    updateMe,
    info,
    appSettings,
    updateAppSettings,
    toast,
    fail,
    reloadProfiles,
    lock,
  } = useApp();
  const reportTab = useReportTabName();
  const [fonts, setFonts] = useState<string[]>([]);
  const [autostart, setAutostart] = useState<boolean | null>(null);
  const [storage, setStorage] = useState("");
  const [name, setName] = useState(me?.name ?? "");
  // A picked photo goes to the crop dialog first and is saved only after "Save".
  const [cropFile, setCropFile] = useState<File | null>(null);
  const [pw, setPw] = useState({
    old: "",
    next: "",
    again: "",
    err: null as string | null,
    oldErr: null as string | null,
  });
  // Another page can open a specific tab (for example, "Change commands…" in Flow).
  const [want] = useState(takeWantedTab);
  const [tab, setTabState] = useState<Tab>(() => {
    const kept = recall<Tab>("settingsTab");
    return want ?? (kept && TABS.some((x) => x.id === kept) ? kept : "appearance");
  });
  useEffect(() => {
    remember("settingsTab", tab);
  }, [tab]);
  // Phone: the section list first; a chosen section replaces the list, with a "Back" button.
  const narrow = useNarrow();
  const [picked, setPicked] = useState(() => want !== null || recall(OPEN_SECTION) === true);
  useEffect(() => remember(OPEN_SECTION, null), []);
  const setTab = (x: Tab) => {
    setTabState(x);
    setPicked(true);
  };
  // … also while Settings is already open: a click on the access request in the top card.
  useEffect(
    () =>
      onSettingsTab(() => {
        const w = takeWantedTab();
        if (w) setTab(w);
      }),
    [],
  );

  useEffect(() => {
    api
      .listFonts()
      .then(setFonts)
      .catch(() => setFonts([]));
    autostartIsOn()
      .then(setAutostart)
      .catch(() => setAutostart(null));
    api
      .storageDir()
      .then(setStorage)
      .catch(() => {});
  }, []);
  const [shownName, setShownName] = useState(me?.name);
  if (shownName !== me?.name) {
    setShownName(me?.name);
    setName(me?.name ?? "");
  }

  const setA = (patch: Partial<Appearance>) => setSetting("appearance", { ...appearance, ...patch }).catch(fail);
  const themed = THEMED.has(appearance.style);
  const knobs = STYLE_KNOBS[appearance.style] ?? [];
  const pct = (v: number) => `${Math.round(v * 100)}%`;
  const volume = typeof settings.volume === "number" ? settings.volume : 0.7;

  const changeAvatar = () => {
    const input = document.createElement("input");
    input.type = "file";
    input.accept = "image/*";
    input.onchange = () => {
      const f = input.files?.[0];
      if (f) setCropFile(f);
    };
    input.click();
  };
  const saveAvatar = async ({ bytes, mime }: { bytes: Uint8Array; mime: string }) => {
    try {
      const a = await api.putFile(bytes, { name: "avatar", mime, kind: "avatar", day: today() });
      const old = settings.avatarId as string | undefined;
      await setSetting("avatarId", a.id);
      if (old) api.deleteAttachment(old).catch(() => {});
      setCropFile(null);
    } catch (e) {
      fail(e);
    }
  };

  const moveStorage = async () => {
    const dir = await openDialog({ directory: true, multiple: false });
    if (typeof dir !== "string") return;
    try {
      const m = await api.moveStorage(dir);
      updateMe(m);
      const p = await api.storageDir();
      setStorage(p);
      toast(t("set.moved", { path: p }));
    } catch (e) {
      fail(e);
    }
  };

  const pickExport = async () => {
    const dir = await openDialog({ directory: true, multiple: false });
    if (typeof dir === "string") setSetting("exportDir", dir).catch(fail);
  };

  return (
    <>
      <TopBar title={t("set.title")} />
      <div className="page settings-layout">
        <nav className="settings-nav" aria-label={t("set.title")} hidden={narrow && picked}>
          {tabsFor(isAndroid(), !!me).map((x) => (
            <button
              key={x.id}
              className="nav-item"
              aria-current={tab === x.id && (!narrow || picked) ? "page" : undefined}
              onClick={() => setTab(x.id)}
            >
              <Icon name={x.icon} />
              <span>{t(x.label)}</span>
            </button>
          ))}
        </nav>
        <div className="settings-body" hidden={narrow && !picked}>
          {narrow && (
            <button className="btn sm" data-back style={{ alignSelf: "flex-start" }} onClick={() => setPicked(false)}>
              <Icon name="chevronLeft" size={16} />
              {t("common.back")}
            </button>
          )}
          {tab === "appearance" && (
            <Section title={t("set.appearance")}>
              <Field label={t("set.style")}>
                <div className="row wrap">
                  {STYLES.map((s) => (
                    <StylePreview
                      key={s}
                      id={s}
                      label={t(`set.style.${s}`)}
                      active={appearance.style === s}
                      onClick={() => setA(switchStyle(appearance, s))}
                    />
                  ))}
                </div>
              </Field>
              <Field label={t("set.theme")}>
                <Segmented<ThemeMode>
                  value={appearance.theme}
                  onChange={(v) => setA({ theme: v })}
                  label={t("set.theme")}
                  options={[
                    { value: "system", label: t("set.theme.system") },
                    { value: "light", label: t("set.theme.light") },
                    { value: "dark", label: t("set.theme.dark") },
                  ]}
                />
              </Field>
              <Field label={t("set.accent")}>
                <div className="row wrap">
                  {(STYLE_ACCENTS[appearance.style] ?? ACCENTS).map((c) => (
                    <button
                      key={c}
                      type="button"
                      aria-label={c}
                      aria-pressed={appearance.accent === c}
                      onClick={() => setA({ accent: c })}
                      style={{
                        width: 30,
                        height: 30,
                        borderRadius: "50%",
                        background: c,
                        border: "3px solid var(--base)",
                        cursor: "pointer",
                        outline: appearance.accent === c ? "2px solid var(--ink)" : "1px solid var(--line)",
                      }}
                    />
                  ))}
                  <input
                    type="color"
                    value={appearance.accent}
                    onChange={(e) => setA({ accent: e.target.value })}
                    aria-label={t("set.accent")}
                    style={{ width: 40, height: 32, border: 0, background: "none", cursor: "pointer" }}
                  />
                </div>
              </Field>
              {themed && (
                <>
                  <Field label={t("set.accent2")}>
                    <div className="row wrap">
                      {(STYLE_ACCENTS[appearance.style] ?? ACCENTS).map((c) => (
                        <button
                          key={c}
                          type="button"
                          aria-label={c}
                          aria-pressed={appearance.accent2 === c}
                          onClick={() => setA({ accent2: c })}
                          style={{
                            width: 30,
                            height: 30,
                            borderRadius: "50%",
                            background: c,
                            border: "3px solid var(--base)",
                            cursor: "pointer",
                            outline: appearance.accent2 === c ? "2px solid var(--ink)" : "1px solid var(--line)",
                          }}
                        />
                      ))}
                      <input
                        type="color"
                        value={appearance.accent2}
                        onChange={(e) => setA({ accent2: e.target.value })}
                        aria-label={t("set.accent2")}
                        style={{ width: 40, height: 32, border: 0, background: "none", cursor: "pointer" }}
                      />
                    </div>
                  </Field>
                  <div
                    style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(240px, 1fr))", gap: 16 }}
                  >
                    <Slider
                      label={t("set.effects")}
                      value={appearance.effects}
                      min={0}
                      max={1}
                      step={0.05}
                      format={pct}
                      onChange={(v) => setA({ effects: v })}
                    />
                    <Slider
                      label={t("set.glow")}
                      value={appearance.glow}
                      min={0}
                      max={1}
                      step={0.05}
                      format={pct}
                      onChange={(v) => setA({ glow: v })}
                    />
                    {knobs.includes("texture") && (
                      <Slider
                        label={t("set.texture")}
                        value={appearance.texture}
                        min={0}
                        max={1}
                        step={0.05}
                        format={pct}
                        onChange={(v) => setA({ texture: v })}
                      />
                    )}
                  </div>
                  {knobs.includes("mood") && (
                    <>
                      <Field label={t("set.mood")}>
                        {/* A chosen mood turns off "by time of day": an explicit user choice wins. */}
                        <Segmented<WinterMood>
                          value={winterMood(appearance)}
                          label={t("set.mood")}
                          onChange={(v) => setA({ mood: v, moodAuto: false })}
                          options={WINTER_MOODS.map((m) => ({ value: m, label: t(`set.mood.${m}`) }))}
                        />
                      </Field>
                      <Toggle
                        checked={appearance.moodAuto}
                        onChange={(v) => setA({ moodAuto: v })}
                        label={t("set.moodAuto")}
                        hint={t("set.moodAutoHint")}
                      />
                    </>
                  )}
                  {(knobs.includes("particles") ||
                    knobs.includes("fog") ||
                    knobs.includes("candle") ||
                    knobs.includes("aurora") ||
                    knobs.includes("frost") ||
                    knobs.includes("triumph")) && (
                    <div className="row wrap" style={{ gap: 20 }}>
                      {knobs.includes("candle") && (
                        <Toggle
                          checked={appearance.candle}
                          onChange={(v) => setA({ candle: v })}
                          label={t("set.candle")}
                        />
                      )}
                      {knobs.includes("particles") && (
                        <Toggle
                          checked={appearance.particles}
                          onChange={(v) => setA({ particles: v })}
                          label={t(
                            appearance.style === "grimoire"
                              ? "set.particles.grimoire"
                              : appearance.style === "citadel"
                                ? "set.particles.citadel"
                                : appearance.style === "winter"
                                  ? "set.particles.winter"
                                  : "set.particles",
                          )}
                        />
                      )}
                      {knobs.includes("aurora") && (
                        <Toggle
                          checked={appearance.aurora}
                          onChange={(v) => setA({ aurora: v })}
                          label={t("set.aurora")}
                        />
                      )}
                      {knobs.includes("frost") && (
                        <Toggle
                          checked={appearance.frost}
                          onChange={(v) => setA({ frost: v })}
                          label={t("set.frost")}
                        />
                      )}
                      {knobs.includes("triumph") && (
                        <Toggle
                          checked={appearance.triumph}
                          onChange={(v) => setA({ triumph: v })}
                          label={t("set.triumph")}
                        />
                      )}
                      {knobs.includes("fog") && (
                        <Toggle
                          checked={appearance.fog}
                          onChange={(v) => setA({ fog: v })}
                          label={t(appearance.style === "winter" ? "set.fog.winter" : "set.fog")}
                        />
                      )}
                    </div>
                  )}
                  <p className="muted small">{t("set.perStyleHint")}</p>
                  {appearance.reduceMotion && <p className="muted small">{t("set.effectsOffByMotion")}</p>}
                </>
              )}
              <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(240px, 1fr))", gap: 16 }}>
                <label className="field">
                  <span className="row">
                    <span className="grow">{t("set.tint")}</span>
                    <i
                      style={{
                        width: 18,
                        height: 18,
                        borderRadius: 5,
                        background: hslToHex(appearance.tintHue, 0.45, 0.6),
                      }}
                    />
                  </span>
                  <input
                    className="range"
                    type="range"
                    min={0}
                    max={360}
                    value={appearance.tintHue}
                    onChange={(e) => setA({ tintHue: Number(e.target.value) })}
                    style={{
                      background: "linear-gradient(90deg,#e57373,#ffd54f,#81c784,#4fc3f7,#7986cb,#ba68c8,#e57373)",
                    }}
                  />
                </label>
                <Slider
                  label={t("set.tintStrength")}
                  value={appearance.tintStrength}
                  min={0}
                  max={1}
                  step={0.05}
                  format={pct}
                  onChange={(v) => setA({ tintStrength: v })}
                />
                <Slider
                  label={t("set.depth")}
                  value={appearance.depth}
                  min={0}
                  max={2}
                  step={0.1}
                  format={pct}
                  onChange={(v) => setA({ depth: v })}
                />
                <Slider
                  label={t("set.contrast")}
                  value={appearance.contrast}
                  min={0}
                  max={1}
                  step={0.05}
                  format={pct}
                  onChange={(v) => setA({ contrast: v })}
                />
                <Slider
                  label={t("set.fontSize")}
                  value={appearance.fontSize}
                  min={12}
                  max={22}
                  step={1}
                  format={(v) => `${v}px`}
                  onChange={(v) => setA({ fontSize: v })}
                />
                <Field label={t("set.font")}>
                  <select
                    className="select"
                    value={appearance.fontFamily}
                    onChange={(e) => setA({ fontFamily: e.target.value })}
                  >
                    <option value="">{t("set.fontDefault")}</option>
                    {fonts.map((f) => (
                      <option key={f} value={f} style={{ fontFamily: f }}>
                        {f}
                      </option>
                    ))}
                  </select>
                </Field>
              </div>
              <Toggle
                checked={appearance.reduceMotion}
                onChange={(v) => setA({ reduceMotion: v })}
                label={t("set.reduceMotion")}
              />
              {/* Cursor applies only to the Flow terminal, which phones do not have. */}
              {!isAndroid() && (
                <Field label={t("set.cursor")}>
                  <div className="row wrap">
                    <Segmented<CursorStyle>
                      value={appearance.cursor}
                      onChange={(v) => setA({ cursor: v })}
                      label={t("set.cursor")}
                      options={[
                        { value: "block", label: t("set.cursor.block") },
                        { value: "bar", label: t("set.cursor.bar") },
                        { value: "underline", label: t("set.cursor.underline") },
                      ]}
                    />
                    <Toggle
                      checked={appearance.cursorBlink}
                      onChange={(v) => setA({ cursorBlink: v })}
                      label={t("set.cursorBlink")}
                    />
                  </div>
                </Field>
              )}
            </Section>
          )}

          {tab === "language" && (
            <Section title={t("set.language")}>
              <Field label={t("set.language")}>
                <LangSelect
                  value={lang}
                  label={t("set.language")}
                  onChange={(v) => {
                    setSetting("lang", v).catch(fail);
                    updateAppSettings({ uiLang: v }).catch(() => {});
                  }}
                />
              </Field>
              <Field label={t("set.reportTab")}>
                <input
                  className="input"
                  style={{ maxWidth: 320 }}
                  defaultValue={typeof settings.reportTabName === "string" ? settings.reportTabName : ""}
                  placeholder={reportTab}
                  maxLength={40}
                  onBlur={(e) => setSetting("reportTabName", e.target.value.trim()).catch(fail)}
                />
              </Field>
            </Section>
          )}

          {tab === "profile" && me && (
            <Section title={t("set.profile")}>
              <div className="row wrap" style={{ gap: 16 }}>
                <Avatar name={me.name} color={me.color} avatarId={settings.avatarId as string | undefined} size="lg" />
                <button className="btn" onClick={changeAvatar}>
                  {t("set.changeAvatar")}
                </button>
                {cropFile && <AvatarCropper file={cropFile} onCancel={() => setCropFile(null)} onSave={saveAvatar} />}
                {typeof settings.avatarId === "string" && (
                  <button
                    className="btn ghost"
                    onClick={() => {
                      const id = settings.avatarId as string;
                      setSetting("avatarId", null)
                        .then(() => api.deleteAttachment(id))
                        .catch(fail);
                    }}
                  >
                    {t("set.removeAvatar")}
                  </button>
                )}
              </div>
              <form
                className="row wrap"
                style={{ alignItems: "flex-end" }}
                onSubmit={(e) => {
                  e.preventDefault();
                  api
                    .renameProfile(me.id, name.trim())
                    .then((m) => {
                      updateMe(m);
                      setName(m.name);
                      reloadProfiles();
                      toast(t("common.saved"));
                    })
                    .catch(fail);
                }}
              >
                <Field label={t("set.profileName")}>
                  <input
                    className="input"
                    value={name}
                    onChange={(e) => setName(e.target.value)}
                    maxLength={60}
                    required
                    style={{ width: 280 }}
                  />
                </Field>
                <button className="btn" disabled={!name.trim() || name.trim() === me.name}>
                  {t("common.save")}
                </button>
              </form>
              <Field label={t("set.login")}>
                <input className="input" value={me.login} readOnly disabled style={{ width: 280 }} />
              </Field>
              {/* Without a confirmation field, one typo in the new password would leave only the recovery key.
                  Errors are shown under their field (the WebKitGTK native hint is English and invisible); stale ones
                  disappear. */}
              <form
                className="stack"
                style={{ gap: 10, maxWidth: 420 }}
                noValidate
                onSubmit={(e) => {
                  e.preventDefault();
                  const next = pw.next;
                  const err = pwProblem(pw.next, pw.again);
                  if (err) {
                    setPw((p) => ({ ...p, err: t(err), oldErr: null }));
                    return;
                  }
                  setPw((p) => ({ ...p, err: null, oldErr: null }));
                  api
                    .changePassword(pw.old, next)
                    .then(async () => {
                      setPw({ old: "", next: "", again: "", err: null, oldErr: null });
                      toast(t("set.passwordChanged"));
                      // Fingerprint login stores the old password: re-encrypt it for the new one (or disable it if the
                      // user cancels).
                      if (
                        fingerprintOn(me.id) &&
                        !(await enableFingerprint(me.id, next, t("fp.reasonEnable")).catch(() => false))
                      )
                        forgetFingerprint(me.id);
                    })
                    .catch((x) =>
                      setPw((p) =>
                        errorCode(x) === "wrong_secret"
                          ? { ...p, oldErr: t("unlock.wrong") }
                          : { ...p, err: errorMessage(x) },
                      ),
                    );
                }}
              >
                <h3>{t("set.changePassword")}</h3>
                <Field label={t("set.oldPassword")} error={pw.oldErr}>
                  <input
                    className="input"
                    type="password"
                    value={pw.old}
                    onChange={(e) => setPw({ ...pw, old: e.target.value, oldErr: null })}
                    required
                    autoComplete="current-password"
                  />
                </Field>
                <Field label={t("set.newPassword")} hint={t("onb.passwordHint")}>
                  <input
                    className="input"
                    type="password"
                    value={pw.next}
                    onChange={(e) => setPw({ ...pw, next: e.target.value, err: null })}
                    required
                    minLength={MIN_PASSWORD}
                    autoComplete="new-password"
                  />
                </Field>
                <Field label={t("onb.password2")} error={pw.err}>
                  <input
                    className="input"
                    type="password"
                    value={pw.again}
                    onChange={(e) => setPw({ ...pw, again: e.target.value, err: null })}
                    required
                    autoComplete="new-password"
                  />
                </Field>
                <div>
                  <button className="btn" disabled={!pw.old || !pw.next || !pw.again}>
                    {t("set.changePassword")}
                  </button>
                </div>
              </form>
              <FingerprintSetting key={me.id} profileId={me.id} />
              {/* Phone: there is no profile menu in the section bar, so the profile can be locked here. */}
              {narrow && (
                <div>
                  <button className="btn" onClick={lock}>
                    <Icon name="lock" size={16} />
                    {t("prof.lock")}
                  </button>
                </div>
              )}
            </Section>
          )}

          {tab === "storage" && (
            <Section title={t("set.storage")}>
              <DataFolder />
              <Field label={t("set.storageDir")} hint={t("set.storageHint")}>
                <div className="row wrap">
                  <code className="inset" style={{ padding: "8px 12px", overflowWrap: "anywhere", flex: 1 }}>
                    {storage}
                  </code>
                  <button className="btn" onClick={moveStorage}>
                    {t("set.moveStorage")}
                  </button>
                </div>
              </Field>
              <Field label={t("set.exportDir")}>
                <div className="row wrap">
                  <code className="inset" style={{ padding: "8px 12px", overflowWrap: "anywhere", flex: 1 }}>
                    {typeof settings.exportDir === "string" && settings.exportDir
                      ? settings.exportDir
                      : t("set.exportDefault", { login: me?.login ?? "" })}
                  </code>
                  <button className="btn" onClick={pickExport}>
                    {t("common.choose")}
                  </button>
                  {typeof settings.exportDir === "string" && settings.exportDir && (
                    <button className="btn ghost" onClick={() => setSetting("exportDir", "").catch(fail)}>
                      {t("common.reset")}
                    </button>
                  )}
                </div>
              </Field>
            </Section>
          )}

          {tab === "notes" && (
            <Section title={t("set.notes")}>
              <NotesStorage />
            </Section>
          )}

          {tab === "sync" && (
            <Section title={t("sync.title")}>
              <SyncSettings />
            </Section>
          )}
          {tab === "flow" && (
            <>
              <Section title={t("set.flow")}>
                <FlowSettings />
              </Section>
              <Section title={t("snip.title")}>
                <SnippetsSettings />
              </Section>
              <Section title={t("price.title")}>
                <PricesSettings />
              </Section>
              <Section title={t("logs.title")}>
                <FlowLogsSettings />
              </Section>
            </>
          )}
          {tab === "access" && !isAndroid() && <AccessSettings onOpenSync={() => setTab("sync")} />}
          {tab === "local" && (
            <>
              <Section title={t("set.local")}>
                <LocalAgentSettings />
              </Section>
              <Section title={t("local.sync.title")}>
                <LocalSyncSettings />
              </Section>
            </>
          )}
          {tab === "agents" && (
            <>
              <Section title={t("set.agents")}>
                <AgentsSettings />
              </Section>
              <Section title={t("claudeDir.title")}>
                <ClaudeDirSettings />
              </Section>
            </>
          )}

          {tab === "sounds" && (
            <Section title={t("set.sounds")}>
              <SoundPicker
                label={t("set.notifySound")}
                role="notify"
                value={soundSetting(settings.notifySound)}
                onChange={(v) => setSetting("notifySound", v).catch(fail)}
              />
              <SoundPicker
                label={t("set.agentSound")}
                role="agent"
                value={soundSetting(settings.agentSound)}
                onChange={(v) => setSetting("agentSound", v).catch(fail)}
              />
              <SoundPicker
                label={t("set.reminderSound")}
                role="reminder"
                value={soundSetting(settings.reminderSound)}
                onChange={(v) => setSetting("reminderSound", v).catch(fail)}
              />
              <div style={{ maxWidth: 360 }}>
                <Slider
                  label={t("set.volume")}
                  value={volume}
                  min={0}
                  max={1}
                  step={0.05}
                  format={pct}
                  onChange={(v) => setSetting("volume", v).catch(fail)}
                />
              </div>
            </Section>
          )}
          {tab === "sounds" && (
            <Section title={t("set.reminders")}>
              <Field label={t("set.longTask")} hint={t("set.longTaskHint")}>
                <select
                  className="select"
                  style={{ width: 220 }}
                  value={String(typeof settings.longTaskHours === "number" ? settings.longTaskHours : 2)}
                  onChange={(e) => setSetting("longTaskHours", Number(e.target.value)).catch(fail)}
                >
                  {[0, 1, 1.5, 2, 3, 4].map((h) => (
                    <option key={h} value={h}>
                      {h ? t("set.longTaskHours", { h: h.toLocaleString(localeOf(lang)) }) : t("set.longTaskOff")}
                    </option>
                  ))}
                </select>
              </Field>
            </Section>
          )}

          {tab === "system" && (
            <Section title={t("set.system")}>
              {autostart !== null && (
                <Toggle
                  checked={autostart}
                  label={t("set.autostart")}
                  hint={t("set.autostartHint")}
                  onChange={(v) =>
                    (v ? autostartOn() : autostartOff())
                      .then(() => autostartIsOn())
                      .then(setAutostart)
                      .catch(fail)
                  }
                />
              )}
              <Toggle
                checked={appSettings.closeToTray}
                label={t("set.closeToTray")}
                hint={t("set.closeToTrayHint")}
                onChange={(v) => updateAppSettings({ closeToTray: v }).catch(fail)}
              />
              <Toggle
                checked={settings.copyOnSelect !== false}
                label={t("set.copyOnSelect")}
                hint={t("set.copyOnSelectHint")}
                onChange={(v) => setSetting("copyOnSelect", v).catch(fail)}
              />
            </Section>
          )}

          {tab === "about" && (
            <Section title={t("set.about")}>
              <div className="stack small" style={{ gap: 6 }}>
                <div>
                  <b>{t("set.version")}:</b>{" "}
                  <span className="tabular" data-testid="app-version">
                    {info?.version ?? "—"}
                  </span>
                  {info?.portable ? ` (${t("set.portable")})` : ""}
                </div>
                <div className="muted" style={{ overflowWrap: "anywhere" }}>
                  <b>{t("set.dataDir")}:</b> {info?.dataDir}
                </div>
              </div>
              {/* The button does not shrink below its label: the hint wraps below it when it does not fit alongside. */}
              <div className="row wrap" style={{ marginTop: 10, gap: 8 }}>
                {/* On a phone the logs folder is closed to other apps, so the log is handed over via "Share". */}
                {isAndroid() ? (
                  <button className="btn sm" style={{ flex: "none" }} onClick={() => api.shareLogs().catch(fail)}>
                    <Icon name="share" size={15} />
                    {t("set.shareLogs")}
                  </button>
                ) : (
                  <button className="btn sm" style={{ flex: "none" }} onClick={() => api.openLogs().catch(fail)}>
                    <Icon name="folder" size={15} />
                    {t("set.openLogs")}
                  </button>
                )}
                <span className="muted small" style={{ minWidth: "min(16em, 100%)", flex: "1 1 16em" }}>
                  {t("set.logsHint")}
                </span>
              </div>
              <AppUpdate current={info?.version} />
            </Section>
          )}
        </div>
      </div>
    </>
  );
}

/** Flow: projects folder on the right and the agent for new channels. */
function FlowSettings() {
  const t = useT();
  const { settings, setSetting, fail } = useApp();
  const [agents, setAgents] = useState<{ id: string; name: string }[]>([]);
  const [tmux, setTmux] = useState<boolean | null>(null);
  const [shells, setShells] = useState<{ path: string; name: string }[]>([]);
  useEffect(() => {
    api.flowAgents().then(setAgents).catch(fail);
    api.flowShells().then(setShells).catch(fail);
    api
      .flowTmuxAvailable()
      .then(setTmux)
      .catch(() => setTmux(null));
  }, [fail]);
  const shell = shells.some((s) => s.path === settings.flowShell) ? (settings.flowShell as string) : "";
  const root = typeof settings.flowRoot === "string" ? settings.flowRoot : "";
  const pick = async () => {
    const dir = await openDialog({ directory: true, multiple: false, defaultPath: root || undefined });
    if (typeof dir === "string") setSetting("flowRoot", dir).catch(fail);
  };
  return (
    <>
      <Field label={t("set.flowRoot")} hint={t("set.flowRootHint")}>
        <div className="row wrap">
          <code className="inset" style={{ padding: "8px 12px", overflowWrap: "anywhere", flex: 1 }}>
            {root || t("set.flowRootNone")}
          </code>
          <button className="btn" onClick={pick}>
            {root ? t("flow.changeRoot") : t("flow.pickRoot")}
          </button>
        </div>
      </Field>
      <Field label={t("set.flowAgent")}>
        <select
          className="input"
          style={{ maxWidth: 320 }}
          value={typeof settings.flowAgent === "string" ? settings.flowAgent : "claude"}
          onChange={(e) => setSetting("flowAgent", e.target.value).catch(fail)}
        >
          {agents
            .filter((a) => a.id !== "custom")
            .map((a) => (
              <option key={a.id} value={a.id}>
                {a.id === "local" ? t("flow.agentLocal") : a.name}
              </option>
            ))}
        </select>
      </Field>
      <Field label={t("set.flowShell")} hint={t("set.flowShellHint")}>
        <select
          className="input"
          style={{ maxWidth: 320 }}
          value={shell}
          onChange={(e) => setSetting("flowShell", e.target.value).catch(fail)}
        >
          <option value="">{t("set.flowShellDefault")}</option>
          {shells.map((s) => (
            <option key={s.path} value={s.path}>
              {s.name}
            </option>
          ))}
        </select>
      </Field>
      {tmux !== null &&
        (tmux ? (
          <Toggle
            checked={settings.flowTmux !== false}
            label={t("set.flowTmux")}
            hint={t("set.flowTmuxHint")}
            onChange={(v) => setSetting("flowTmux", v).catch(fail)}
          />
        ) : (
          <p className="muted small" style={{ margin: 0 }}>
            {t("set.flowTmuxMissing")}
          </p>
        ))}
      <Toggle
        checked={settings.flowRestore !== false}
        label={t("set.flowRestore")}
        hint={t("set.flowRestoreHint")}
        onChange={(v) => setSetting("flowRestore", v).catch(fail)}
      />
      <Toggle
        checked={settings.flowWorklog !== false}
        label={t("set.flowWorklog")}
        hint={t("set.flowWorklogHint")}
        onChange={(v) => setSetting("flowWorklog", v).catch(fail)}
      />
      <Toggle
        checked={settings.flowNotify !== false}
        label={t("set.flowNotify")}
        hint={t("set.flowNotifyHint")}
        onChange={(v) => setSetting("flowNotify", v).catch(fail)}
      />
    </>
  );
}
