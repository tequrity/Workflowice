// Settings → Sync. Off until the user connects: everything stays on this device. Two paths: connect via string/QR to a
// server or another PC, or (PC only) host sync on this one.
import { listen } from "@tauri-apps/api/event";
import { isTauri } from "@tauri-apps/api/core";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import {
  disable as autostartOff,
  enable as autostartOn,
  isEnabled as autostartIsOn,
} from "@tauri-apps/plugin-autostart";
import { useCallback, useEffect, useRef, useState } from "react";
import {
  api,
  type Checked,
  type DirectState,
  type HubFirewall,
  type HubStatus,
  type SyncDevice,
  type SyncView,
} from "../api";
import { useLang, useT, isolate } from "../i18n";
import { fileSize } from "../lib/format";
import { checkHubAddress, firewallShown, hubState } from "../lib/hub";
import { ago, diagnosisVerdict, linkKind, statusKey } from "../lib/sync";
import { isAndroid } from "../lib/platform";
import { isLocalAddress, localNetworkGranted, needsLocalNetwork } from "../lib/localNetwork";
import { scanQr } from "../lib/scan";
import { useApp } from "../state/app";
import { Icon } from "./Icon";
import { LocalNetworkNotice, syncAddresses, useLocalNetwork } from "./LocalNetwork";
import { Confirm, Field, Modal, NumberInput, Segmented, Toggle } from "./ui";

const PAIR_SECONDS = 5 * 60;
/** "Tray and autostart" offer after enabling hosting, once per profile. */
const KEEP_ASKED = "hubKeepAsked";

export function SyncSettings() {
  const t = useT();
  const { fail } = useApp();
  const [view, setView] = useState<SyncView | null>(null);
  // Hosting is PC-only (Android has no hub_* commands).
  const [hub, setHub] = useState<HubStatus | null>(null);
  const pc = !isAndroid();

  // State is re-read every five seconds: the same error shows one message, not a new one each time.
  const lastErr = useRef<string | null>(null);
  const reload = useCallback(
    () =>
      Promise.all([
        api
          .syncStatus()
          .then((v) => {
            lastErr.current = null;
            setView(v);
          })
          .catch((e) => {
            const m = e instanceof Error ? e.message : String(e);
            if (m !== lastErr.current) {
              lastErr.current = m;
              fail(e);
            }
          }),
        pc
          ? api
              .hubStatus()
              .then(setHub)
              .catch(() => setHub(null))
          : null,
      ]),
    [fail, pc],
  );
  useEffect(() => {
    void reload();
    if (!isTauri()) return;
    const offs = ["sync-status", "hub-status"].map((e) => listen(e, () => void reload()));
    // The outgoing queue changes with edits, so re-read it while the page is open.
    const timer = window.setInterval(() => void reload(), 5000);
    return () => {
      for (const off of offs) off.then((f) => f());
      window.clearInterval(timer);
    };
  }, [reload]);

  if (!view) return null;
  const sharing = pc && (view.source === "hub" || !!hub?.enabled);
  return (
    <div className="stack" style={{ gap: 16 }}>
      <p className="muted">{t("sync.intro")}</p>
      {view.copied && <CopiedNotice onDone={reload} />}
      {sharing && hub ? (
        <HubCard hub={hub} onChange={reload} />
      ) : view.connected ? (
        <Connected view={view} onChange={reload} />
      ) : (
        <Connect onDone={reload} canShare={pc} />
      )}
    </div>
  );
}

/**
 * The profile was copied from another installation (data folder, backup on another PC or phone), so it is disconnected
 * from sync to keep two copies from sharing one device identity and token.
 */
function CopiedNotice({ onDone }: { onDone: () => void }) {
  const t = useT();
  const { fail } = useApp();
  return (
    <div className="inset stack" style={{ padding: "12px 14px", gap: 8 }} role="status" data-testid="sync-copied">
      <div className="row wrap" style={{ gap: 8, alignItems: "center" }}>
        <span className="badge warn">{t("sync.copiedBadge")}</span>
        <strong>{t("sync.copiedTitle")}</strong>
      </div>
      <p className="muted small" style={{ margin: 0 }}>
        {t("sync.copiedText")}
      </p>
      <div className="row wrap">
        <button className="btn" onClick={() => api.syncCopiedDismiss().then(onDone, fail)}>
          {t("sync.copiedDismiss")}
        </button>
      </div>
    </div>
  );
}

/**
 * Before connecting with a string or QR: on Android 17+ asks for the local network if the string leads there. `false`
 * means the user refused and the string has no other address.
 */
function useReachable() {
  const { ensure, dialog } = useLocalNetwork();
  const [refused, setRefused] = useState(false);
  const reachable = async (line: string) => {
    if (localNetworkGranted()) return true;
    const addresses = await api.syncLinkAddresses(line);
    const ok = (await ensure(addresses)) || !addresses.every(isLocalAddress);
    setRefused(!ok);
    return ok;
  };
  return { reachable, dialog, refused, allowed: () => setRefused(false) };
}

export const DEVICE_NAME_KEY = "wf.syncDeviceName";

function Connect({ onDone, canShare }: { onDone: () => void; canShare: boolean }) {
  const t = useT();
  const { fail, toast, settings, setSetting, appSettings, dark } = useApp();
  const [text, setText] = useState("");
  // The device name is remembered on this device, so switching tabs doesn't revert it to the hostname. Not in profile
  // settings: those sync, while each device has its own name.
  const [name, setNameState] = useState(() => localStorage.getItem(DEVICE_NAME_KEY) ?? "");
  const setName = (v: string) => {
    setNameState(v);
    if (v.trim()) localStorage.setItem(DEVICE_NAME_KEY, v);
    else localStorage.removeItem(DEVICE_NAME_KEY);
  };
  const [recovery, setRecovery] = useState("");
  const [busy, setBusy] = useState<"connect" | "share" | null>(null);
  const [keep, setKeep] = useState(false);
  const net = useReachable();
  useEffect(() => {
    api
      .syncDefaultName()
      .then((n) => setNameState((v) => v || n))
      .catch(() => {});
  }, []);
  const kind = linkKind(text);
  const submit = async (line = text) => {
    setBusy("connect");
    try {
      if (!(await net.reachable(line))) return;
      const k = linkKind(line);
      const done = await api.syncConnect(line, name, k === "server" ? recovery : undefined);
      toast(done ? t("sync.connected") : t("sync.needKey"));
      onDone();
    } catch (e) {
      fail(e);
    } finally {
      setBusy(null);
    }
  };
  const share = async () => {
    setBusy("share");
    try {
      await api.hubEnable(name);
      toast(t("sync.hubEnabled"));
      // Once: offer tray and autostart if they are not enabled yet.
      if (settings[KEEP_ASKED] !== true) {
        await setSetting(KEEP_ASKED, true).catch(() => {});
        const auto = await autostartIsOn().catch(() => null);
        if (!appSettings.closeToTray || auto === false) {
          setKeep(true);
          return;
        }
      }
      onDone();
    } catch (e) {
      fail(e);
    } finally {
      setBusy(null);
    }
  };
  return (
    <>
      <ul className="muted small" style={{ margin: 0, paddingInlineStart: 18 }}>
        <li>{t("sync.what")}</li>
        <li>{t("sync.notWhat")}</li>
        <li>{t("sync.e2e")}</li>
      </ul>
      <Field label={t("sync.deviceName")}>
        <input className="input" value={name} maxLength={60} onChange={(e) => setName(e.target.value)} />
      </Field>
      <section
        className="inset stack sync-path"
        style={{ padding: "14px 16px", gap: 12 }}
        aria-label={t("sync.pathServer")}
      >
        <div className="stack" style={{ gap: 2 }}>
          <b>{t("sync.pathServer")}</b>
          <span className="muted small">{t("sync.pathServerHint")}</span>
        </div>
        {isAndroid() && (
          <div>
            <button
              className="btn primary"
              disabled={!!busy}
              onClick={() => {
                scanQr(t, dark)
                  .then((line) => {
                    if (!line) return;
                    setText(line);
                    // A pairing QR from a PC contains everything needed, so connect immediately without an extra tap.
                    if (linkKind(line) === "pair") void submit(line);
                  })
                  .catch(fail);
              }}
            >
              <Icon name="qr" size={16} />
              {t("sync.scan")}
            </button>
          </div>
        )}
        <Field label={t("sync.link")} hint={t("sync.linkHint")} error={text.trim() && !kind ? t("sync.linkBad") : null}>
          <textarea
            className="textarea input mono"
            rows={3}
            value={text}
            spellCheck={false}
            placeholder="wfsync1:…"
            onChange={(e) => setText(e.target.value)}
            style={{ fontSize: 12, resize: "vertical", wordBreak: "break-all" }}
          />
        </Field>
        {kind === "server" && (
          <Field label={t("sync.recoveryOptional")} hint={t("sync.recoveryOptionalHint")}>
            <input
              className="input mono"
              value={recovery}
              spellCheck={false}
              autoComplete="off"
              onChange={(e) => setRecovery(e.target.value)}
            />
          </Field>
        )}
        <div>
          <button className="btn primary" disabled={!kind || !!busy} onClick={() => void submit()}>
            <Icon name="sync" size={16} />
            {busy === "connect" ? t("sync.connecting") : t("sync.connect")}
          </button>
        </div>
        {net.refused && <LocalNetworkNotice onGranted={net.allowed} />}
        {net.dialog}
      </section>
      {canShare && (
        <section
          className="inset stack sync-path"
          style={{ padding: "14px 16px", gap: 12 }}
          aria-label={t("sync.pathHub")}
        >
          <div className="stack" style={{ gap: 2 }}>
            <b>{t("sync.pathHub")}</b>
            <span className="muted small">{t("sync.pathHubHint")}</span>
            <span className="muted small">{t("sync.islands")}</span>
          </div>
          <div>
            <button className="btn" disabled={!!busy} onClick={() => void share()}>
              <Icon name="users" size={16} />
              {busy === "share" ? t("sync.hubEnabling") : t("sync.hubEnable")}
            </button>
          </div>
        </section>
      )}
      {keep && (
        <KeepAlive
          onClose={() => {
            setKeep(false);
            onDone();
          }}
        />
      )}
    </>
  );
}

/** One-time offer after enabling hosting: stay in the tray and start with the system. */
function KeepAlive({ onClose }: { onClose: () => void }) {
  const t = useT();
  const { fail, appSettings, updateAppSettings } = useApp();
  const [auto, setAuto] = useState<boolean | null>(null);
  useEffect(() => {
    autostartIsOn()
      .then(setAuto)
      .catch(() => setAuto(null));
  }, []);
  return (
    <Modal
      title={t("sync.hub.keepTitle")}
      onClose={onClose}
      footer={
        <button className="btn primary" onClick={onClose}>
          {t("sync.hub.keepDone")}
        </button>
      }
    >
      <p className="muted" style={{ marginTop: 0 }}>
        {t("sync.hub.keepText")}
      </p>
      <div className="stack" style={{ gap: 12 }}>
        <Toggle
          checked={appSettings.closeToTray}
          label={t("set.closeToTray")}
          hint={t("set.closeToTrayHint")}
          onChange={(v) => updateAppSettings({ closeToTray: v }).catch(fail)}
        />
        {auto !== null && (
          <Toggle
            checked={auto}
            label={t("set.autostart")}
            hint={t("set.autostartHint")}
            onChange={(v) =>
              (v ? autostartOn() : autostartOff())
                .then(() => autostartIsOn())
                .then(setAuto)
                .catch(fail)
            }
          />
        )}
      </div>
    </Modal>
  );
}

/** "This PC hosts sync" card. */
function HubCard({ hub, onChange }: { hub: HubStatus; onChange: () => void }) {
  const t = useT();
  const { fail, toast } = useApp();
  const [pairOpen, setPairOpen] = useState(false);
  const [reissue, setReissue] = useState(false);
  const [off, setOff] = useState(false);
  const [wipe, setWipe] = useState(false);
  const [fw, setFw] = useState<HubFirewall | null>(null);
  const devices = useDevices();

  useEffect(() => {
    if (!hub.port) return;
    api
      .hubFirewall()
      .then(setFw)
      .catch(() => setFw(null));
  }, [hub.port]);

  const run = async (f: () => Promise<unknown>, done?: string) => {
    try {
      await f();
      if (done) toast(done);
      onChange();
    } catch (e) {
      fail(e);
    }
  };
  const st = hubState(hub);
  const tone =
    st === "running"
      ? "var(--ok)"
      : st === "starting"
        ? "var(--accent)"
        : st === "portChanged"
          ? "var(--warn)"
          : "var(--danger)";

  return (
    <>
      <div
        className="inset stack"
        style={{ padding: "12px 14px", gap: 6 }}
        role="status"
        aria-live="polite"
        data-testid="hub-status"
      >
        <div className="row" style={{ gap: 10, alignItems: "center" }}>
          <span
            aria-hidden="true"
            style={{ width: 10, height: 10, borderRadius: "50%", background: tone, flex: "none" }}
          />
          <b className="grow">
            {st === "portChanged" && hub.portChanged
              ? t("sync.hub.portChanged", hub.portChanged)
              : t(`sync.hub.${st === "portChanged" ? "running" : st}`)}
          </b>
        </div>
        {st === "error" && hub.error && <span className="small error-text">{hub.error}</span>}
        {st === "starting" && <span className="muted small">{t("sync.hub.startingHint")}</span>}
        {st === "portChanged" && <span className="small">{t("sync.hub.portChangedHint")}</span>}
        {hub.addresses.length ? (
          <span className="muted small" style={{ overflowWrap: "anywhere" }}>
            {t("sync.hub.addrs", { addrs: hub.addresses.join(", ") })}
          </span>
        ) : (
          <span className="small error-text">{t("sync.hub.noAddrs")}</span>
        )}
        {hub.fingerprint && (
          <span className="muted small mono" style={{ overflowWrap: "anywhere" }}>
            {t("sync.hub.fingerprint", { fp: isolate(hub.fingerprint) })}
          </span>
        )}
      </div>

      <div className="row wrap">
        <button className="btn primary" disabled={!hub.running} onClick={() => setPairOpen(true)}>
          <Icon name="qr" size={16} />
          {t("sync.addDevice")}
        </button>
      </div>

      <DeviceList devices={devices.list} offline={t("sync.devicesOffline")} onRevoked={devices.load} />

      <PhoneApp hub={hub} run={run} />

      {firewallShown(fw) && <FirewallHint fw={fw} />}

      <details className="sync-fold" open={!hub.addresses.length || undefined}>
        <summary>{t("sync.hub.more")}</summary>
        <div className="stack" style={{ gap: 16, marginTop: 12 }}>
          <ExtraAddresses hub={hub} onSave={(list) => run(() => api.hubSetAddresses(list))} />
          <PortSetting hub={hub} onSave={(port) => run(() => api.hubSetPort(port))} />
          <div>
            <button className="btn" onClick={() => setReissue(true)}>
              <Icon name="restore" size={16} />
              {t("sync.hub.reissue")}
            </button>
          </div>
        </div>
      </details>

      <p className="muted small" style={{ margin: 0 }}>
        {t("sync.islands")}
      </p>
      <div>
        <button
          className="btn danger"
          onClick={() => {
            setWipe(false);
            setOff(true);
          }}
        >
          {t("sync.hub.disable")}
        </button>
      </div>

      {pairOpen && (
        <PairDialog
          make={api.hubPair}
          onClose={() => {
            setPairOpen(false);
            void devices.load();
            onChange();
          }}
        />
      )}
      {reissue && (
        <Confirm
          danger
          text={t("sync.hub.reissueConfirm")}
          yesLabel={t("sync.hub.reissue")}
          onNo={() => setReissue(false)}
          onYes={() => {
            setReissue(false);
            void run(() => api.hubReissue(), t("sync.hub.reissued")).then(devices.load);
          }}
        />
      )}
      {off && (
        <Confirm
          danger
          yesLabel={t("sync.hub.disable")}
          onNo={() => setOff(false)}
          onYes={() => {
            setOff(false);
            void run(() => api.hubDisable(wipe), t("sync.hub.disabled"));
          }}
          text={
            <div className="stack" style={{ gap: 10 }}>
              <span>{t("sync.hub.disableConfirm")}</span>
              <label className="row" style={{ gap: 8, alignItems: "flex-start" }}>
                <input type="checkbox" checked={wipe} onChange={(e) => setWipe(e.target.checked)} />
                <span>
                  {t("sync.hub.wipe")}
                  <br />
                  <span className="muted small">{t("sync.hub.wipeHint")}</span>
                </span>
              </label>
            </div>
          }
        />
      )}
    </>
  );
}

/** Phone updates: the APK this PC serves to connected phones. Collapsed since it is needed once per
 *  release; the published version is visible in the header anyway. The core validates the file (package id, manifest version). */
function PhoneApp({ hub, run }: { hub: HubStatus; run: (f: () => Promise<unknown>, done?: string) => Promise<void> }) {
  const t = useT();
  const lang = useLang();
  const { fail, toast } = useApp();
  const [busy, setBusy] = useState(false);
  const a = hub.app;
  const pick = async () => {
    try {
      const path = await openDialog({
        multiple: false,
        directory: false,
        filters: [{ name: "Android APK", extensions: ["apk"] }],
      });
      if (typeof path !== "string") return;
      setBusy(true);
      const st = await api.hubAppPublish(path);
      toast(t("sync.hub.appPublished", { version: st.app?.version ?? "" }));
      await run(async () => {});
    } catch (e) {
      fail(e);
    } finally {
      setBusy(false);
    }
  };
  return (
    <details className="sync-fold" data-testid="hub-app">
      <summary>{a ? t("sync.hub.app", { version: a.version }) : t("sync.hub.appNone")}</summary>
      <div className="stack" style={{ gap: 8, marginTop: 10 }}>
        {a && (
          <span className="small">
            {t("sync.hub.appInfo", { version: a.version, code: a.versionCode, size: fileSize(a.size, lang) })}
          </span>
        )}
        <span className="muted small">{t("sync.hub.appHint")}</span>
        <span className="muted small">{t("sync.hub.appSigned")}</span>
        <div className="row wrap" style={{ gap: 8 }}>
          <button className="btn" disabled={busy} onClick={() => void pick()}>
            <Icon name="download" size={16} />
            {t(a ? "sync.hub.appPickOther" : "sync.hub.appPick")}
          </button>
          {a && (
            <button
              className="btn"
              disabled={busy}
              onClick={() => void run(() => api.hubAppRemove(), t("sync.hub.appRemoved"))}
            >
              {t("sync.hub.appRemove")}
            </button>
          )}
        </div>
      </div>
    </details>
  );
}

/** Firewall commands to copy: allow and (collapsed) revert. The app itself changes nothing on the system. */
function FirewallHint({ fw }: { fw: HubFirewall & { port: number } }) {
  const t = useT();
  const { fail, toast } = useApp();
  const copy = (s: string) => navigator.clipboard.writeText(s).then(() => toast(t("common.copied")), fail);
  const known = fw.kind !== "unknown" && !!fw.allow;
  const label = fw.kind === "windows" ? "Windows" : fw.kind;
  return (
    <details className="sync-fold" data-testid="hub-firewall">
      <summary>{known ? t("sync.hub.fw", { kind: label ?? "", port: fw.port }) : t("sync.hub.fwUnknown")}</summary>
      <div className="stack" style={{ gap: 8, marginTop: 10 }}>
        {known ? (
          <>
            <span className="muted small">{t("sync.hub.fwHint")}</span>
            <pre className="inset small cmd-block">{fw.allow}</pre>
            <div>
              <button className="btn sm" onClick={() => void copy(fw.allow!)}>
                <Icon name="copy" size={14} />
                {t("common.copy")}
              </button>
            </div>
            {fw.undo && (
              <details className="sync-fold">
                <summary>{t("sync.hub.fwUndo")}</summary>
                <pre className="inset small cmd-block" style={{ marginTop: 8 }}>
                  {fw.undo}
                </pre>
                <div style={{ marginTop: 8 }}>
                  <button className="btn sm" onClick={() => void copy(fw.undo!)}>
                    <Icon name="copy" size={14} />
                    {t("common.copy")}
                  </button>
                </div>
              </details>
            )}
          </>
        ) : (
          <span className="muted small">{t("sync.hub.fwUnknownHint", { port: fw.port })}</span>
        )}
      </div>
    </details>
  );
}

function ExtraAddresses({ hub, onSave }: { hub: HubStatus; onSave: (list: string[]) => Promise<void> }) {
  const t = useT();
  const [text, setText] = useState("");
  const check = text.trim() ? checkHubAddress(text, hub.port, hub.manualAddresses) : null;
  const error = check && !check.ok ? t(`sync.hub.addr.${check.error}`, { port: hub.port ?? "" }) : null;
  const add = () => {
    if (!check?.ok) return;
    void onSave([...hub.manualAddresses, check.ip]).then(() => setText(""));
  };
  return (
    <div className="field" role="group" aria-label={t("sync.hub.extra")}>
      <span>{t("sync.hub.extra")}</span>
      {hub.manualAddresses.length > 0 && (
        <div className="row wrap" style={{ gap: 6 }}>
          {hub.manualAddresses.map((ip) => (
            <span key={ip} className="badge chip mono">
              {ip}
              <button
                className="chip-x"
                aria-label={t("sync.hub.remove", { ip })}
                onClick={() => void onSave(hub.manualAddresses.filter((x) => x !== ip))}
              >
                <Icon name="x" size={12} />
              </button>
            </span>
          ))}
        </div>
      )}
      <div className="row">
        <input
          className="input mono grow"
          value={text}
          placeholder="10.8.0.2"
          spellCheck={false}
          autoComplete="off"
          inputMode="decimal"
          aria-label={t("sync.hub.extra")}
          aria-invalid={!!error || undefined}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => e.key === "Enter" && add()}
        />
        <button className="btn" disabled={!check?.ok} onClick={add}>
          <Icon name="plus" size={16} />
          {t("sync.hub.add")}
        </button>
      </div>
      {error ? (
        <small className="error-text">{error}</small>
      ) : (
        <small className="muted">{t("sync.hub.extraHint")}</small>
      )}
    </div>
  );
}

function PortSetting({ hub, onSave }: { hub: HubStatus; onSave: (port: number | null) => Promise<void> }) {
  const t = useT();
  const [manual, setManual] = useState(hub.portManual);
  const [port, setPort] = useState(hub.port ?? 41000);
  // Core state changed (different port, auto/manual), so show it.
  const key = `${hub.port}:${hub.portManual}`;
  const [seen, setSeen] = useState(key);
  if (seen !== key) {
    setSeen(key);
    setManual(hub.portManual);
    setPort(hub.port ?? 41000);
  }
  const pick = (v: "auto" | "manual") => {
    setManual(v === "manual");
    if (v === "auto" && hub.portManual) void onSave(null);
  };
  const dirty = manual && (!hub.portManual || port !== hub.port);
  return (
    <div className="field" role="group" aria-label={t("sync.hub.port")}>
      <span>
        {t("sync.hub.port")}
        {hub.port ? ` · ${hub.port}` : ""}
      </span>
      <div className="row wrap" style={{ gap: 10, alignItems: "center" }}>
        <Segmented
          value={manual ? "manual" : "auto"}
          label={t("sync.hub.port")}
          onChange={pick}
          options={[
            { value: "auto", label: t("sync.hub.portAuto") },
            { value: "manual", label: t("sync.hub.portManual") },
          ]}
        />
        {manual && (
          <>
            <NumberInput
              value={port}
              onChange={setPort}
              min={1024}
              max={65535}
              label={t("sync.hub.port")}
              width={120}
            />
            <button className="btn" disabled={!dirty} onClick={() => void onSave(port)}>
              {t("sync.hub.apply")}
            </button>
          </>
        )}
      </div>
      <small className="muted">{t("sync.hub.portHint")}</small>
    </div>
  );
}

function useDevices() {
  const [list, setList] = useState<{ me: string; devices: SyncDevice[] } | null>(null);
  const load = useCallback(
    () =>
      api
        .syncDevices()
        .then(setList)
        .catch(() => setList(null)),
    [],
  );
  useEffect(() => {
    void load();
  }, [load]);
  return { list, load };
}

/** Device list with "Revoke" (you cannot revoke yourself). */
function DeviceList({
  devices,
  offline,
  onRevoked,
}: {
  devices: { me: string; devices: SyncDevice[] } | null;
  offline: string;
  onRevoked: () => void;
}) {
  const t = useT();
  const lang = useLang();
  const { fail, toast } = useApp();
  const [revoke, setRevoke] = useState<SyncDevice | null>(null);
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), 30_000);
    return () => window.clearInterval(timer);
  }, []);
  return (
    // Not a Field: a <label> around the "Revoke" buttons would trigger the first one on a click anywhere in the list.
    <div className="field" role="group" aria-label={t("sync.devices")}>
      <span>{t("sync.devices")}</span>
      {devices ? (
        <div className="stack" style={{ gap: 6 }}>
          {devices.devices
            .filter((d) => !d.revoked)
            .map((d) => (
              <div key={d.id} className="row inset" style={{ padding: "8px 12px", gap: 10, alignItems: "center" }}>
                <span className="grow">
                  <b>{d.name}</b>
                  {d.id === devices.me && <span className="muted small"> · {t("sync.thisDevice")}</span>}
                  <br />
                  <span className="muted small">{t("sync.seen", { when: ago(d.seenAt, now, lang) })}</span>
                </span>
                {d.id !== devices.me && (
                  <button className="btn sm" onClick={() => setRevoke(d)}>
                    <Icon name="x" size={14} />
                    {t("sync.revoke")}
                  </button>
                )}
              </div>
            ))}
        </div>
      ) : (
        <span className="muted small">{offline}</span>
      )}
      {revoke && (
        <Confirm
          danger
          text={t("sync.revokeConfirm", { name: revoke.name })}
          yesLabel={t("sync.revoke")}
          onNo={() => setRevoke(null)}
          onYes={() => {
            const id = revoke.id;
            setRevoke(null);
            api
              .syncRevoke(id)
              .then(() => toast(t("sync.revoked")), fail)
              .finally(onRevoked);
          }}
        />
      )}
    </div>
  );
}

function Connected({ view, onChange }: { view: SyncView; onChange: () => void }) {
  const t = useT();
  const lang = useLang();
  const { fail, toast } = useApp();
  const devices = useDevices();
  const [pairOpen, setPairOpen] = useState(false);
  const [keyShown, setKeyShown] = useState<string | null>(null);
  const [off, setOff] = useState(false);
  const [wipe, setWipe] = useState(false);
  const [recovery, setRecovery] = useState("");
  const [now, setNow] = useState(() => Date.now());
  // Connected to a hosting PC: "PC unreachable" instead of "Server unreachable".
  const fromPc = view.source === "pc";

  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), 30_000);
    return () => window.clearInterval(timer);
  }, []);

  const sk = statusKey(view);
  const label = fromPc && sk === "sync.st.offline" ? t("sync.st.pcOffline") : t(sk);
  const tone =
    sk === "sync.st.ok"
      ? "var(--ok)"
      : sk === "sync.st.syncing" || sk === "sync.st.waiting"
        ? "var(--accent)"
        : "var(--danger)";
  const run = async (f: () => Promise<unknown>, done?: string) => {
    try {
      await f();
      if (done) toast(done);
      onChange();
    } catch (e) {
      fail(e);
    }
  };

  return (
    <>
      <div className="inset stack" style={{ padding: "12px 14px", gap: 6 }} role="status" aria-live="polite">
        {/* On a narrow screen the button wraps below the status instead of squeezing it to one word per line. */}
        <div className="row wrap" style={{ gap: 10, alignItems: "center" }}>
          <span
            aria-hidden="true"
            style={{ width: 10, height: 10, borderRadius: "50%", background: tone, flex: "none" }}
          />
          <b className="grow" style={{ minWidth: "min(13em, 80%)" }}>
            {label}
            {view.state === "ok" && view.lastOk ? ` · ${ago(view.lastOk, now, lang)}` : ""}
          </b>
          <button className="btn sm" onClick={() => void run(() => api.syncNow())} disabled={view.state === "needsKey"}>
            <Icon name="sync" size={14} />
            {t("sync.now")}
          </button>
        </div>
        {needsLocalNetwork(syncAddresses(view)) && (
          <LocalNetworkNotice onGranted={() => void run(() => api.syncNow())} />
        )}
        {fromPc && view.state === "offline" && <PcUnreachable name={view.device ?? ""} onChange={onChange} />}
        {view.message && view.state !== "ok" && <span className="small error-text">{view.message}</span>}
        <span className="muted small">
          {fromPc
            ? t("sync.pcLine", { addrs: view.addresses.join(", ") })
            : t("sync.server", { server: view.server ?? "", addrs: view.addresses.join(", ") })}
          {view.pending > 0 && ` · ${t("sync.pending", { n: view.pending })}`}
          {view.filesLeft > 0 && ` · ${t("sync.filesLeft", { n: view.filesLeft })}`}
        </span>
      </div>

      {view.direct && <DirectPath direct={view.direct} onChange={onChange} />}

      {view.state === "needsKey" && (
        <Field label={t("sync.enterKey")} hint={t("sync.enterKeyHint")}>
          <div className="row">
            <input
              className="input mono grow"
              value={recovery}
              spellCheck={false}
              autoComplete="off"
              onChange={(e) => setRecovery(e.target.value)}
            />
            <button
              className="btn primary"
              disabled={!recovery.trim()}
              onClick={() => void run(() => api.syncSetRecovery(recovery), t("sync.connected"))}
            >
              {t("common.save")}
            </button>
          </div>
        </Field>
      )}

      <div className="row wrap">
        <button className="btn" disabled={view.state === "needsKey"} onClick={() => setPairOpen(true)}>
          <Icon name="plus" size={16} />
          {t("sync.addDevice")}
        </button>
        <button
          className="btn"
          disabled={view.state === "needsKey"}
          onClick={() => api.syncRecoveryKey().then(setKeyShown).catch(fail)}
        >
          <Icon name="lock" size={16} />
          {t("sync.showKey")}
        </button>
      </div>

      <DeviceList
        devices={devices.list}
        offline={t(fromPc ? "sync.devicesOfflinePc" : "sync.devicesOffline")}
        onRevoked={() => {
          void devices.load();
          onChange();
        }}
      />

      <div>
        <button
          className="btn danger"
          onClick={() => {
            setWipe(false);
            setOff(true);
          }}
        >
          {t("sync.disable")}
        </button>
      </div>

      {pairOpen && (
        <PairDialog
          make={api.syncPair}
          onClose={() => {
            setPairOpen(false);
            void devices.load();
          }}
        />
      )}
      {keyShown && (
        <Modal
          title={t("sync.keyTitle")}
          onClose={() => setKeyShown(null)}
          footer={
            <button
              className="btn primary"
              onClick={() => navigator.clipboard.writeText(keyShown).then(() => toast(t("common.copied")), fail)}
            >
              <Icon name="copy" size={16} />
              {t("common.copy")}
            </button>
          }
        >
          <p className="muted">{t("sync.keyHint")}</p>
          <div className="recovery-key inset" style={{ userSelect: "all" }}>
            {keyShown}
          </div>
        </Modal>
      )}
      {off && (
        <Confirm
          danger
          yesLabel={t("sync.disable")}
          onNo={() => setOff(false)}
          onYes={() => {
            setOff(false);
            void run(() => api.syncDisconnect(wipe && !fromPc), t("sync.disabled"));
          }}
          text={
            <div className="stack" style={{ gap: 10 }}>
              <span>{t("sync.disableConfirm")}</span>
              {/* Storage on another PC is wiped by the host ("Stop hosting"), not by a connected device. */}
              {!fromPc && (
                <label className="row" style={{ gap: 8, alignItems: "flex-start" }}>
                  <input type="checkbox" checked={wipe} onChange={(e) => setWipe(e.target.checked)} />
                  <span>
                    {t("sync.wipe")}
                    <br />
                    <span className="muted small">{t("sync.wipeHint")}</span>
                  </span>
                </label>
              )}
            </div>
          }
        />
      )}
    </>
  );
}

/** PC unreachable: "Why?" checks each address separately and names the cause; "Scan QR again"
 *  picks up the PC's new addresses and port without a new device (camera on phone, string on PC). */
function PcUnreachable({ name, onChange }: { name: string; onChange: () => void }) {
  const t = useT();
  const { fail, toast, dark } = useApp();
  const [checks, setChecks] = useState<Checked[] | null>(null);
  const [busy, setBusy] = useState(false);
  const [paste, setPaste] = useState<string | null>(null);
  const net = useReachable();
  const why = () => {
    setBusy(true);
    setChecks(null);
    api
      .syncDiagnose()
      .then(setChecks, fail)
      .finally(() => setBusy(false));
  };
  const apply = async (line: string) => {
    try {
      // After a refusal the notice above says what to do.
      if (!(await net.reachable(line))) return;
      const r = await api.syncRescan(line, name);
      setPaste(null);
      setChecks(null);
      toast(t(`sync.pc.rescanned.${r}`));
      onChange();
    } catch (e) {
      fail(e);
    }
  };
  // No camera or no permission: say why and offer the same step by hand.
  const scan = () =>
    scanQr(t, dark).then(
      (line) => {
        if (line) void apply(line);
      },
      (e) => {
        fail(e);
        setPaste("");
      },
    );
  const verdict = checks && diagnosisVerdict(checks);
  return (
    <div className="stack" style={{ gap: 8 }}>
      {net.dialog}
      {/* After the check, the generic causes and advice do not repeat the verdict, which names the specific cause and action. */}
      {!verdict && <span className="small">{t("sync.pcOfflineHint")}</span>}
      <div className="row wrap" style={{ gap: 8 }}>
        <button className="btn sm sync-why" disabled={busy} onClick={why}>
          <Icon name="search" size={14} />
          {busy ? t("sync.pc.checking") : t("sync.pc.why")}
        </button>
        {isAndroid() ? (
          <button className="btn sm" onClick={() => void scan()}>
            <Icon name="qr" size={14} />
            {t("sync.pc.rescan")}
          </button>
        ) : (
          <button className="btn sm" onClick={() => setPaste("")}>
            <Icon name="qr" size={14} />
            {t("sync.pc.rescanPaste")}
          </button>
        )}
      </div>
      {verdict && (
        <div
          className="stack"
          style={{
            gap: 4,
            padding: "8px 10px",
            borderInlineStart: "3px solid var(--accent)",
            borderRadius: 6,
            background: "color-mix(in srgb, var(--accent) 7%, transparent)",
          }}
          data-testid="pc-diagnosis"
          aria-live="polite"
        >
          <span className="small">{t(`sync.pc.v.${verdict}`)}</span>
          <ul className="muted small" style={{ margin: 0, paddingInlineStart: 18 }}>
            {checks.map((c) => (
              <li key={c.addr}>
                <span className="mono">{c.addr}</span> — {t(`sync.pc.k.${c.result.kind}`)}
                {c.result.detail ? ` (${c.result.detail})` : ""}
              </li>
            ))}
          </ul>
        </div>
      )}
      {!verdict && <span className="muted small">{t("sync.pc.rescanHint")}</span>}
      {paste !== null && (
        <Modal
          title={t("sync.pc.rescanPaste")}
          onClose={() => setPaste(null)}
          footer={
            <button className="btn primary" disabled={linkKind(paste) !== "pair"} onClick={() => void apply(paste)}>
              <Icon name="sync" size={16} />
              {t("sync.pc.rescanApply")}
            </button>
          }
        >
          <p className="muted">{t("sync.pc.rescanHint")}</p>
          <textarea
            className="textarea input mono"
            rows={3}
            value={paste}
            spellCheck={false}
            placeholder="wfsync1p:…"
            autoFocus
            onChange={(e) => setPaste(e.target.value)}
            style={{ fontSize: 12, resize: "vertical", wordBreak: "break-all", width: "100%" }}
          />
        </Modal>
      )}
    </div>
  );
}

/** "Add device": a 5-minute QR plus the same string as text (for PCs). `make` comes from the server or from this PC's hosting. */
function PairDialog({
  onClose,
  make: request,
}: {
  onClose: () => void;
  make: () => Promise<{ text: string; svg: string }>;
}) {
  const t = useT();
  const { fail, toast } = useApp();
  const [pair, setPair] = useState<{ text: string; svg: string } | null>(null);
  const [left, setLeft] = useState(PAIR_SECONDS);
  // Each "New code" click is a new request; an older result arriving later is discarded.
  const [nonce, setNonce] = useState(0);
  // The owner passes a new close function on every render (state refreshes every five seconds), so the latest one is
  // kept in a ref; otherwise each render would create a new code.
  const close = useRef(onClose);
  useEffect(() => {
    close.current = onClose;
  });
  const req = useRef(request);
  useEffect(() => {
    let live = true;
    req
      .current()
      .then((p) => {
        if (live) {
          setPair(p);
          setLeft(PAIR_SECONDS);
        }
      })
      .catch((e) => {
        if (live) {
          fail(e);
          close.current();
        }
      });
    return () => {
      live = false;
    };
  }, [nonce, fail]);
  const make = () => {
    setPair(null);
    setNonce((n) => n + 1);
  };
  useEffect(() => {
    const timer = window.setInterval(() => setLeft((v) => Math.max(0, v - 1)), 1000);
    return () => window.clearInterval(timer);
  }, []);
  const expired = left === 0;
  return (
    <Modal
      title={t("sync.addDevice")}
      onClose={onClose}
      footer={
        <>
          <button
            className="btn"
            disabled={!pair || expired}
            onClick={() => pair && navigator.clipboard.writeText(pair.text).then(() => toast(t("common.copied")), fail)}
          >
            <Icon name="copy" size={16} />
            {t("sync.copyLink")}
          </button>
          <button className="btn" onClick={make}>
            <Icon name="sync" size={16} />
            {t("sync.newCode")}
          </button>
        </>
      }
    >
      <p className="muted">{t("sync.pairHint")}</p>
      <div style={{ display: "grid", placeItems: "center", minHeight: 280 }}>
        {pair && !expired ? (
          // The QR is always black on white in both themes so any camera can read it.
          <div
            aria-label={t("sync.qr")}
            role="img"
            style={{ width: 280, height: 280, background: "#fff", borderRadius: 12, padding: 8 }}
            dangerouslySetInnerHTML={{
              __html: pair.svg.replace(/<\?xml[^>]*>/, "").replace("<svg", '<svg width="100%" height="100%"'),
            }}
          />
        ) : (
          <span className="muted">{expired ? t("sync.expired") : t("sync.making")}</span>
        )}
      </div>
      <p className="muted small" style={{ textAlign: "center" }}>
        {expired ? "" : t("sync.expiresIn", { m: Math.floor(left / 60), s: String(left % 60).padStart(2, "0") })}
      </p>
      <p className="small error-text" role="note">
        {t("sync.pairWarn")}
      </p>
    </Modal>
  );
}

/** The direct path to the sync node: no VPN or tunnel, from any network. Off by default; the line under the switch
 *  says how the node is reached now. */
function DirectPath({ direct, onChange }: { direct: NonNullable<SyncView["direct"]>; onChange: () => void }) {
  const t = useT();
  const { ensure, dialog } = useLocalNetwork();
  const set = async (on: boolean) => {
    // A refusal doesn't stop it: the usual address still works, and the notice above explains.
    if (on) await ensure(direct.addresses ?? []);
    await api.syncDirectSet(on);
    onChange();
  };
  const relay =
    direct.relay === "public"
      ? t("sync.direct.relayPublic")
      : direct.relay && direct.relay !== "off" && direct.relay !== "none"
        ? t("sync.direct.relayOwn", { url: direct.relay })
        : null;
  const line: Record<DirectState, string | null> = {
    off: null,
    unsupported: t("sync.direct.unsupported"),
    waiting: t("sync.direct.waiting"),
    direct: t("sync.direct.direct"),
    relay: t("sync.direct.relay", { relay: relay ?? "" }),
  };
  const tone =
    direct.state === "direct" || direct.state === "relay" ? "ok" : direct.state === "unsupported" ? "warn" : "";
  return (
    <>
      {dialog}
      <Toggle
        checked={direct.state !== "off"}
        label={t("sync.direct.toggle")}
        hint={t("sync.direct.hint")}
        onChange={(v) => void set(v)}
      >
        {line[direct.state] && (
          <span className={`toggle-status ${tone}`} role="status">
            <span>
              {line[direct.state]}
              {relay && direct.state !== "relay" && direct.state !== "unsupported" ? ` · ${relay}` : ""}
            </span>
          </span>
        )}
      </Toggle>
    </>
  );
}
