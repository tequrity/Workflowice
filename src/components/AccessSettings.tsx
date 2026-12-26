// "Settings → Access to Flow" (desktop): the person's other devices that may work with the agents on this computer.
import { useCallback, useEffect, useState } from "react";
import { remoteHost, type RemoteDevice, type RemoteLogRow, type RemoteRequest } from "../api/remote";
import { isolate, localeOf, useLang, useT } from "../i18n";
import { dayKey, formatDay, hhmm, today } from "../lib/dates";
import { connectedDevices, refreshRemoteAccess, useRemoteAccess, waitingRequest } from "../lib/remoteAccess";
import { useApp } from "../state/app";
import { endedText, InviteDialog, KindMark, LevelPick, RequestDialog, Warning, type AccessLevel } from "./AccessDialog";
import { FirewallHint, FirewallUndo, useFlowFirewall } from "./FirewallHint";
import { Icon } from "./Icon";
import { Toggle } from "./ui";

const LOG_SHORT = 20;
/** Reading and typing from afar don't change the state, so the log is read again by itself while somebody is here. */
const LOG_EVERY_MS = 15_000;

/** "14:02" today, otherwise with the day. */
function when(ms: number, lang: string): string {
  const day = dayKey(new Date(ms));
  return day === today() ? hhmm(ms) : `${formatDay(day, lang, { day: "numeric", month: "short" })}, ${hhmm(ms)}`;
}

function RequestRow({ r, onAllow }: { r: RemoteRequest; onAllow: () => void }) {
  const t = useT();
  const { fail } = useApp();
  return (
    <div className="access-device ask">
      <KindMark kind={r.kind} />
      <span className="access-text">
        <b>{t("access.asks", { name: isolate(r.name || t("access.unknown")) })}</b>
        <span className="small">{t(r.known ? "access.known" : "access.askNote")}</span>
      </span>
      <button className="btn danger" onClick={() => void remoteHost.refuse(r.id).catch(fail)}>
        {t("access.refuse")}
      </button>
      <button className="btn primary" onClick={onAllow}>
        {t("access.allow")}
      </button>
    </div>
  );
}

function DeviceRow({ d }: { d: RemoteDevice }) {
  const t = useT();
  const lang = useLang();
  const { fail } = useApp();
  const [open, setOpen] = useState<"level" | "revoke" | null>(null);
  const [level, setLevel] = useState<AccessLevel>("view");
  const name = isolate(d.name || t("access.unknown"));
  // The core tells about the change by itself; after an error the list is read again in case it is out of date.
  const act = (p: Promise<void>) => {
    setOpen(null);
    p.catch((e) => {
      fail(e);
      void refreshRemoteAccess();
    });
  };
  if (open === "revoke")
    return (
      <div className="access-device revoke" role="group" aria-label={t("access.revokeAsk", { name })}>
        <span className="access-text">
          <b>{t("access.revokeAsk", { name })}</b>
          <span className="small">{t("access.revokeText")}</span>
          <span className="small">{t("access.revokeStolen")}</span>
        </span>
        <button className="btn" autoFocus onClick={() => setOpen(null)}>
          {t("access.keep")}
        </button>
        <button className="btn danger" onClick={() => act(remoteHost.revoke(d.id))}>
          {t("access.revoke")}
        </button>
      </div>
    );
  return (
    <div className="access-device" role="group" aria-label={d.name}>
      <KindMark kind={d.kind} />
      <span className="access-text">
        <b>
          <bdi>{d.name || t("access.unknown")}</bdi>
        </b>
        {d.connections > 0 ? (
          <span className="small access-live">
            <i aria-hidden />
            {t("access.live", { n: d.connections })}
          </span>
        ) : (
          <span className="small muted">
            {d.lastSeen ? t("access.seen", { when: when(d.lastSeen, lang) }) : t("access.never")}
          </span>
        )}
      </span>
      <span className={`badge${d.level === "control" ? " warn" : ""}`}>
        {t(d.level === "none" ? "access.noAccess" : `access.${d.level}`)}
      </span>
      <button
        className="btn sm"
        aria-expanded={open === "level"}
        onClick={() => {
          setLevel(d.level === "control" ? "control" : "view");
          setOpen(open ? null : "level");
        }}
      >
        {t("access.changeLevel")}
      </button>
      <button className="btn sm danger" onClick={() => setOpen("revoke")}>
        {t("access.revoke")}
      </button>
      {open === "level" && (
        <div className="access-change">
          <LevelPick value={level} onChange={setLevel} />
          <div className="row">
            <button className="btn primary" onClick={() => act(remoteHost.setLevel(d.id, level))}>
              {t("access.done")}
            </button>
            <button className="btn" onClick={() => setOpen(null)}>
              {t("common.cancel")}
            </button>
          </div>
        </div>
      )}
    </div>
  );
}

function Log() {
  const t = useT();
  const lang = useLang();
  const { state } = useRemoteAccess();
  const [rows, setRows] = useState<RemoteLogRow[]>([]);
  const [all, setAll] = useState(false);
  const load = useCallback(() => {
    remoteHost
      .log()
      .then(setRows)
      .catch(() => {});
  }, []);
  useEffect(load, [load, state]);
  const live = connectedDevices(state).length > 0;
  useEffect(() => {
    if (!live) return;
    const timer = setInterval(load, LOG_EVERY_MS);
    return () => clearInterval(timer);
  }, [live, load]);
  const own = (r: RemoteLogRow) => r.device === null && (r.what === "on" || r.what === "off");
  return (
    <section className="content-card access">
      <h2>{t("access.log")}</h2>
      <p className="muted small">{t("access.logHint")}</p>
      {rows.length === 0 ? (
        <p className="muted">{t("access.logEmpty")}</p>
      ) : (
        <table className="access-log">
          <tbody>
            {(all ? rows : rows.slice(0, LOG_SHORT)).map((r, i) => (
              <tr key={`${r.at}-${i}`}>
                <td className="muted">{when(r.at, lang)}</td>
                <td>
                  <b>
                    <bdi>{own(r) ? t("access.thisPc") : r.name || t("access.unknown")}</bdi>
                  </b>
                </td>
                <td>
                  {t(`access.log.${r.what}`)}
                  {r.count > 1 && (
                    <span className="muted tabular"> × {new Intl.NumberFormat(localeOf(lang)).format(r.count)}</span>
                  )}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      {!all && rows.length > LOG_SHORT && (
        <div className="row">
          <button className="btn sm" onClick={() => setAll(true)}>
            {t("access.logAll", { n: rows.length })}
          </button>
        </div>
      )}
    </section>
  );
}

type Dialog = { step: "invite" } | { step: "request"; request: RemoteRequest } | null;

export function AccessSettings({ onOpenSync }: { onOpenSync: () => void }) {
  const t = useT();
  const { fail } = useApp();
  const access = useRemoteAccess();
  const [dialog, setDialog] = useState<Dialog>(null);
  const [opening, setOpening] = useState(false);
  const { state } = access;
  const usual = state?.usualPort ?? null;
  const fw = useFlowFirewall(usual, false);
  const fwCode = useFlowFirewall(state?.running ? usual : null, true);
  const request = waitingRequest(access);
  // The code did its work: the words take its place. Only here: an open words step never changes to another request.
  if (dialog?.step === "invite" && !opening && request) setDialog({ step: "request", request });
  // The window was closed from elsewhere (access turned off): there is no code to show.
  if (dialog?.step === "invite" && !opening && state && !state.pairing) setDialog(null);
  if (!state) return null;

  const pairing = state.pairing;
  const invite = (phone: boolean) => {
    setDialog({ step: "invite" });
    setOpening(true);
    remoteHost
      .pair(phone)
      .then(refreshRemoteAccess)
      .catch((e) => {
        setDialog(null);
        fail(e);
      })
      .finally(() => setOpening(false));
  };
  const cancel = () => {
    setDialog(null);
    remoteHost.pairCancel().catch(fail);
  };
  const toggle = (on: boolean) =>
    remoteHost
      .switch(on)
      .catch(fail)
      .finally(() => void refreshRemoteAccess());
  const dialogCode = !!pairing?.code;
  const devices = state.devices.filter((d) => d.revoked === null);
  const problem = state.on && !state.running;

  return (
    <>
      <section className="content-card access">
        <h2>{t("access.title")}</h2>
        <Toggle checked={state.on} onChange={toggle} label={t("access.on")} />
        <p className="muted small">{t(state.on ? "access.hintOn" : "access.hintOff")}</p>
        {problem && (
          <Warning>
            {state.error ? (
              <>
                <b>{t("access.stopped")}</b> <bdi>{state.error}</bdi> {t("access.stoppedTry")}
              </>
            ) : (
              t("access.starting")
            )}
          </Warning>
        )}
        {state.running && state.addresses.length === 0 && <Warning>{t("access.noAddress")}</Warning>}
        {/* Nobody has ever got in here: the firewall is the likely reason, so the command is shown right away. */}
        {state.running && usual !== null && state.port !== usual && (
          <Warning>{t("access.portTaken", { usual, port: state.port ?? "" })}</Warning>
        )}
        {fw && !state.on && <FirewallUndo fw={fw} />}
        {fw && state.running && <FirewallHint key={String(state.reached)} fw={fw} unknown="" open={!state.reached} />}
        {state.listFull && (
          <Warning>
            {t("access.listFull")}{" "}
            <button className="btn sm" onClick={onOpenSync}>
              {t("access.openSync")}
            </button>
          </Warning>
        )}
      </section>
      {state.on && (
        <>
          <section className="content-card access">
            {/* A new code would close the window of the device that is waiting. */}
            <div className="row wrap">
              <h2 className="grow">{t("access.devices")}</h2>
              <button
                className="btn primary"
                disabled={!state.running || opening || !!pairing?.request}
                onClick={() => invite(true)}
              >
                <Icon name="plus" size={15} />
                {t("access.connect")}
              </button>
            </div>
            {request && <RequestRow r={request} onAllow={() => setDialog({ step: "request", request })} />}
            {pairing && !pairing.request && !dialog && (
              <div className="access-device" role="status">
                <span className="access-text">{pairing.ended ? endedText(t, pairing.ended) : t("access.waiting")}</span>
                {!pairing.ended && (
                  <button className="btn sm" onClick={() => setDialog({ step: "invite" })}>
                    {t("access.show")}
                  </button>
                )}
                <button className="btn sm" onClick={cancel}>
                  {t(pairing.ended ? "common.close" : "common.cancel")}
                </button>
              </div>
            )}
            {devices.map((d) => (
              <DeviceRow key={d.id} d={d} />
            ))}
            {devices.length === 0 && !request && <p className="muted">{t("access.none")}</p>}
          </section>
          <Log />
        </>
      )}
      {dialog?.step === "invite" && (
        <InviteDialog
          pairing={opening ? null : pairing}
          port={state.port}
          fw={dialogCode ? fwCode : fw}
          onOpen={invite}
          onClose={cancel}
        />
      )}
      {dialog?.step === "request" && (
        <RequestDialog key={dialog.request.id} request={dialog.request} state={state} onClose={() => setDialog(null)} />
      )}
    </>
  );
}
