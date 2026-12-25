// "Settings → Access to Flow → Connect a device": the code for a phone or a computer, then the four words and what the
// device may do. The words step belongs to one request for its whole life: another request never takes its place under
// the person's hand.
import { useEffect, useState, type ReactNode } from "react";
import { remoteHost, type RemoteHostState, type RemotePairing, type RemoteRequest } from "../api/remote";
import type { HubFirewall } from "../api";
import { isolate, useT } from "../i18n";
import { allowRequest, timeLeft } from "../lib/remoteAccess";
import { useApp } from "../state/app";
import { FirewallHint } from "./FirewallHint";
import { Icon } from "./Icon";
import { Modal } from "./ui";

export type AccessLevel = "view" | "control";

/** How long "Allow" doesn't react after the words appear: they may replace the code just as the person clicks. */
export const ALLOW_AFTER_MS = 1000;
/** How long a code is shown with no device coming before the firewall command unfolds by itself. */
export const SUSPECT_AFTER_MS = 20_000;

export function LevelPick({ value, onChange }: { value: AccessLevel; onChange: (l: AccessLevel) => void }) {
  const t = useT();
  return (
    <>
      <div className="access-levels" role="group" aria-label={t("access.levelLabel")}>
        {(["view", "control"] as const).map((l) => (
          <button key={l} type="button" aria-pressed={value === l} onClick={() => onChange(l)}>
            <b>
              <i aria-hidden />
              {t(`access.${l}`)}
            </b>
            <span>{t(`access.${l}Text`)}</span>
          </button>
        ))}
      </div>
      {value === "control" && (
        <Warning>
          <b>{t("access.controlWarnTitle")}</b> {t("access.controlWarn")}
        </Warning>
      )}
    </>
  );
}

export function Warning({ children }: { children: ReactNode }) {
  return (
    <div className="access-warn" role="status">
      <Icon name="info" size={20} />
      <div>{children}</div>
    </div>
  );
}

export function KindMark({ kind }: { kind: RemoteRequest["kind"] }) {
  const t = useT();
  return (
    <span className="access-kind">
      <Icon name={kind === "phone" ? "phone" : "pc"} size={18} />
      {t(`access.${kind}`)}
    </span>
  );
}

export function endedText(t: ReturnType<typeof useT>, why: NonNullable<RemotePairing["ended"]>): string {
  return t(`access.ended.${why}`);
}

function Countdown({ until }: { until: number }) {
  const t = useT();
  const [at, setAt] = useState(Date.now);
  useEffect(() => {
    const timer = setInterval(() => setAt(Date.now()), 1000);
    return () => clearInterval(timer);
  }, []);
  const [before, after] = t("access.codeLeft").split("{time}");
  return (
    <p>
      {before}
      <b className="tabular">{timeLeft(until, at)}</b>
      {after}
    </p>
  );
}

function CopyRow({ label, value }: { label: string; value: string }) {
  const t = useT();
  const { toast, fail } = useApp();
  return (
    <div className="access-copy">
      <span className="small">{label}</span>
      <code dir="ltr">{value}</code>
      <button
        type="button"
        className="icon-btn"
        aria-label={`${t("common.copy")}: ${label}`}
        title={t("common.copy")}
        onClick={() =>
          navigator.clipboard
            .writeText(value)
            .then(() => toast(t("common.copied")))
            .catch(fail)
        }
      >
        <Icon name="copy" size={16} />
      </button>
    </div>
  );
}

/** The open window's code, or why it closed. */
export function InviteDialog({
  pairing,
  port,
  fw,
  onOpen,
  onClose,
}: {
  pairing: RemotePairing | null;
  port: number | null;
  /** The firewall on this computer, if one runs. */
  fw: (HubFirewall & { port: number }) | null;
  /** Open a window for a phone or for a computer instead of this one. */
  onOpen: (phone: boolean) => void;
  /** Close the dialog and the window. */
  onClose: () => void;
}) {
  const t = useT();
  const phone = !pairing?.code;
  const until = pairing && !pairing.ended ? pairing.until : null;
  const [suspect, setSuspect] = useState<number | null>(null);
  useEffect(() => {
    if (until === null) return;
    const timer = setTimeout(() => setSuspect(until), SUSPECT_AFTER_MS);
    return () => clearTimeout(timer);
  }, [until]);
  const steps = phone ? ["access.phoneStep1", "access.phoneStep2"] : ["access.pcStep1", "access.pcStep2"];
  return (
    <Modal
      title={t("access.connect")}
      onClose={onClose}
      footer={
        <>
          <button className="btn" onClick={onClose}>
            {t(pairing?.ended ? "common.close" : "common.cancel")}
          </button>
          {pairing?.ended && (
            <button className="btn primary" onClick={() => onOpen(phone)}>
              {t("access.again")}
            </button>
          )}
        </>
      }
    >
      <div className="access-dialog">
        {!pairing ? (
          <p role="status">{t("common.loading")}</p>
        ) : pairing.ended ? (
          <p role="alert">{endedText(t, pairing.ended)}</p>
        ) : (
          <div className="access-invite">
            {pairing.svg && (
              <div
                className="access-qr"
                role="img"
                aria-label={t("access.qrAlt")}
                dangerouslySetInnerHTML={{ __html: pairing.svg }}
              />
            )}
            <div className="stack grow">
              <ol>
                {steps.map((s) => (
                  <li key={s}>{t(s as "access.phoneStep1")}</li>
                ))}
                <li>{t("access.step3")}</li>
              </ol>
              {pairing.address && <CopyRow label={t("access.address")} value={pairing.address} />}
              {pairing.code && <CopyRow label={t("access.code")} value={pairing.code} />}
              <Countdown until={pairing.until} />
              {pairing.text && (
                <details>
                  <summary>{t("access.noCamera")}</summary>
                  <CopyRow label={t("access.code")} value={pairing.text} />
                </details>
              )}
              <button className="btn sm access-other" onClick={() => onOpen(!phone)}>
                <Icon name={phone ? "pc" : "phone"} size={16} />
                {t(phone ? "access.otherPc" : "access.otherPhone")}
              </button>
              {port !== null && <p className="muted small">{t("access.noConnect", { port })}</p>}
              {fw && <FirewallHint fw={fw} unknown="" open={until !== null && suspect === until} />}
            </div>
          </div>
        )}
      </div>
    </Modal>
  );
}

/** The words and the level for `request`, as it was when the dialog opened. */
export function RequestDialog({
  request,
  state,
  onClose,
}: {
  request: RemoteRequest;
  state: RemoteHostState | null;
  onClose: () => void;
}) {
  const t = useT();
  const { fail, toast } = useApp();
  const [level, setLevel] = useState<AccessLevel>("view");
  const [ready, setReady] = useState(false);
  const [allowed, setAllowed] = useState(false);
  const pairing = state?.pairing ?? null;
  const here = pairing?.request?.id === request.id;
  const name = isolate(request.name || t("access.unknown"));

  useEffect(() => {
    const timer = setTimeout(() => setReady(true), ALLOW_AFTER_MS);
    return () => clearTimeout(timer);
  }, []);
  // Allowed, and the window has closed without a reason against it: the device is in.
  const done = allowed && !!state?.running && !pairing;
  useEffect(() => {
    if (!done) return;
    toast(t("access.allowed", { name }));
    onClose();
  }, [done]); // eslint-disable-line react-hooks/exhaustive-deps -- once, when it is done

  const allow = () => {
    setAllowed(true);
    allowRequest(request.id, level).catch((e) => {
      setAllowed(false);
      fail(e);
    });
  };
  const refuse = () => {
    remoteHost.refuse(request.id).catch(fail);
    onClose();
  };

  if (!here)
    return (
      <Modal
        title={t("access.asks", { name })}
        onClose={onClose}
        footer={
          <button className="btn" onClick={onClose}>
            {t("common.close")}
          </button>
        }
      >
        <div className="access-dialog">
          {!done && <p role="alert">{pairing?.ended ? endedText(t, pairing.ended) : t("access.ended.gone")}</p>}
        </div>
      </Modal>
    );
  return (
    <Modal
      title={t("access.asks", { name })}
      onClose={onClose}
      footer={
        <>
          <button className="btn danger" onClick={refuse} disabled={allowed}>
            {t("access.refuse")}
          </button>
          <button className="btn primary" onClick={allow} disabled={!ready || allowed}>
            {t(allowed ? "access.finishing" : "access.approve")}
          </button>
        </>
      }
    >
      <div className="access-dialog">
        <div className="access-who">
          <KindMark kind={request.kind} />
          <span className="small">
            {t(`access.${request.kind}Note`)} {t("access.claims")}
          </span>
        </div>
        <ol className="access-words" dir="ltr">
          {request.words.map((w, i) => (
            <li key={i}>
              <small>{i + 1}</small>
              {w}
            </li>
          ))}
        </ol>
        <p>{t(`access.${request.kind}Words`)}</p>
        {request.known && <p>{t("access.known")}</p>}
        <LevelPick value={level} onChange={setLevel} />
      </div>
    </Modal>
  );
}
