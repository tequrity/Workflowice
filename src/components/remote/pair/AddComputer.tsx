// Adding a computer whose Flow this device will work with. On the phone by the QR code from the computer's screen, on a
// computer (or without a camera) by an address and a code. Nothing is stored until the person has said that the words on
// both screens are the same and the computer has let this device in.
import { useCallback, useEffect, useRef, useState, type FormEvent, type ReactNode } from "react";
import { errorCode, errorMessage } from "../../../api";
import { remote, type RemoteComputer, type RemoteOffer } from "../../../api/remote";
import { isolate, useT, type Key } from "../../../i18n";
import { isAndroid } from "../../../lib/platform";
import { PRESENCE_TEXT, presenceState } from "../../../lib/presence";
import { scanQr } from "../../../lib/scan";
import { Icon } from "../../Icon";
import { LocalNetworkNotice, useLocalNetwork } from "../../LocalNetwork";
import { Field } from "../../ui";

/** What leads to a computer: the text of its QR code, or what the person typed. */
type Way = { text: string } | { address: string; code: string };
type Phase =
  | { at: "scan" | "hand" | "connecting" | "cancelled" }
  | { at: "words" | "waiting"; offer: RemoteOffer }
  | { at: "allowed"; offer: RemoteOffer; computer: RemoteComputer }
  | { at: "noNetwork"; way: Way }
  | { at: "failed"; text: string; help: Key | null; again: boolean };

/** A QR code holds only private addresses: other computers can't be reached at all. Any of them stands for the rest. */
const IN_QR = ["192.168.0.1"];

const HELP: Record<string, Key> = {
  remote_offline: "pair.helpOffline",
  remote_pair_code: "pair.helpNew",
  remote_pair_expired: "pair.helpNew",
  remote_pair_declined: "pair.helpNew",
};

/**
 * The core has one attempt at a time and can't stop one halfway, so a new one waits until the one before it is over:
 * otherwise cancelling the old one could hit the new one.
 */
let before: Promise<unknown> = Promise.resolve();

export function AddComputer({
  dark,
  name = "",
  onDone,
  onCancel,
}: {
  /** For the camera screen, which isn't part of the page. */
  dark: boolean;
  /** What this device calls itself on the computer; its usual name if empty. */
  name?: string;
  onDone: (computer: RemoteComputer) => void;
  onCancel: () => void;
}) {
  const t = useT();
  const phone = isAndroid();
  const [phase, setPhase] = useState<Phase>({ at: phone ? "scan" : "hand" });
  const [address, setAddress] = useState("");
  const [code, setCode] = useState("");
  const [cameraTrouble, setCameraTrouble] = useState<string | null>(null);
  const { ensure, dialog } = useLocalNetwork("pair.netWhy");
  /** The attempt on the screen; whatever comes from an older one is undone. */
  const attempt = useRef(0);

  const failed = useCallback(
    (e: unknown) =>
      setPhase({ at: "failed", text: errorMessage(e), help: HELP[errorCode(e) ?? ""] ?? null, again: true }),
    [],
  );

  const connect = useCallback(
    async (way: Way) => {
      const n = ++attempt.current;
      const old = () => attempt.current !== n;
      const reachable = await ensure("text" in way ? IN_QR : [way.address]);
      if (old()) return;
      if (!reachable) return setPhase({ at: "noNetwork", way });
      setPhase({ at: "connecting" });
      const asked = before.then(() => {
        if (old()) return null;
        return "text" in way ? remote.pairQr(way.text, name) : remote.pairCode(way.address, way.code, name);
      });
      before = asked.then(
        (offer) => {
          if (!offer) return;
          if (old()) return remote.pairCancel().catch(() => {});
          setPhase({ at: "words", offer });
        },
        (e) => {
          if (!old()) failed(e);
        },
      );
    },
    [ensure, failed, name],
  );

  const scan = useCallback(async () => {
    setCameraTrouble(null);
    setPhase({ at: "scan" });
    const n = ++attempt.current;
    try {
      // Better now than after the camera and the words: without a screen lock the computer lets no phone in.
      const { problem } = await presenceState();
      if (attempt.current !== n) return;
      if (problem) {
        const text = t(PRESENCE_TEXT[problem] ?? "pair.notConfirmed");
        return setPhase({ at: "failed", text, help: null, again: problem !== "unsupported" });
      }
    } catch (e) {
      return failed(e);
    }
    try {
      const text = await scanQr(t, dark, {
        hint: `${t("pair.aim")} ${t("pair.where")}. ${t("pair.scanOnly")}`,
        denied: t("pair.camDenied"),
        unavailable: t("pair.noCamera"),
      });
      if (text !== null && attempt.current === n) await connect({ text });
    } catch (e) {
      if (attempt.current === n) setCameraTrouble(errorMessage(e));
    }
  }, [connect, dark, failed, t]);

  // The person has just asked for it, so the camera opens without another tap.
  const open = useRef(scan);
  useEffect(() => {
    open.current = scan;
  });
  useEffect(() => {
    if (!phone) return;
    const soon = setTimeout(() => void open.current());
    return () => clearTimeout(soon);
  }, [phone]);

  const drop = useCallback(() => {
    attempt.current++;
    // Whatever is under way. There may be nothing; then this does nothing.
    remote.pairCancel().catch(() => {});
  }, []);
  // Leaving the screen in any way ends the attempt.
  const inHand = useRef(false);
  useEffect(() => {
    inHand.current = phase.at === "words" || phase.at === "waiting";
  });
  useEffect(
    () => () => {
      attempt.current++;
      if (inHand.current) remote.pairCancel().catch(() => {});
    },
    [],
  );

  const same = async (offer: RemoteOffer) => {
    const n = attempt.current;
    setPhase({ at: "waiting", offer });
    const paired = remote.pairConfirm();
    before = paired.catch(() => {});
    try {
      const computer = await paired;
      // Cancelled at the last moment: a computer the person said no to must not stay in the list.
      if (attempt.current !== n) await remote.forget(computer.id).catch(() => {});
      else setPhase({ at: "allowed", offer, computer });
    } catch (e) {
      if (attempt.current === n) failed(e);
    }
  };

  const back = () => {
    if (phase.at === "allowed") return onDone(phase.computer);
    if (phase.at === "words" || phase.at === "waiting") drop();
    attempt.current++;
    onCancel();
  };
  const start = () => (phone ? void scan() : setPhase({ at: "hand" }));

  const offer = "offer" in phase ? phase.offer : null;
  const title = offer ? t("pair.to", { name: isolate(offer.name) }) : t("pair.add");
  let body: ReactNode;
  switch (phase.at) {
    case "scan":
      body = (
        <>
          <div className="pair-camera">
            <i>
              <Icon name="qr" size={80} />
            </i>
            <span>
              {t("pair.aim")}
              <br />
              {t("pair.where")}
            </span>
          </div>
          {cameraTrouble && (
            <p className="pair-trouble" role="alert">
              {cameraTrouble}
            </p>
          )}
          <button className="btn primary pair-wide" onClick={() => void scan()}>
            <Icon name="qr" size={20} />
            {t("pair.scan")}
          </button>
          <button
            className="btn pair-wide"
            onClick={() => {
              // The camera may still be opening: what it brings no longer counts.
              attempt.current++;
              setPhase({ at: "hand" });
            }}
          >
            {t("pair.byHand")}
          </button>
        </>
      );
      break;
    case "hand": {
      const submit = (e: FormEvent) => {
        e.preventDefault();
        void connect({ address: address.trim(), code: code.trim() });
      };
      const field = { className: "input mono", dir: "ltr", spellCheck: false, autoComplete: "off", autoCorrect: "off" };
      body = (
        <form className="pair-stage pair-form" onSubmit={submit}>
          <p>
            {t("pair.handHint")}
            <br />
            <b>{t("pair.where")}</b>
          </p>
          <Field label={t("pair.address")}>
            <input
              {...field}
              autoCapitalize="none"
              placeholder="192.168.1.20:40000"
              value={address}
              onChange={(e) => setAddress(e.target.value)}
            />
          </Field>
          <Field label={t("pair.code")}>
            <input {...field} autoCapitalize="characters" value={code} onChange={(e) => setCode(e.target.value)} />
          </Field>
          <button className="btn primary pair-wide" disabled={!address.trim() || !code.trim()}>
            {t("pair.connect")}
          </button>
          {phone && (
            <button type="button" className="btn pair-wide" onClick={() => void scan()}>
              <Icon name="qr" size={20} />
              {t("pair.scan")}
            </button>
          )}
        </form>
      );
      break;
    }
    case "connecting":
      body = (
        <div className="pair-stage">
          <div className="pair-center">
            <p className="pair-status" role="status">
              <span className="chat-spin" aria-hidden="true" />
              {t("pair.connecting")}
            </p>
            <button className="btn" onClick={back}>
              {t("common.cancel")}
            </button>
          </div>
        </div>
      );
      break;
    case "words":
    case "waiting":
    case "allowed":
      body = (
        <div className="pair-stage">
          <div className="pair-center pair-compare">
            <h2>{t("pair.same")}</h2>
            <ol className="pair-words" dir="ltr" lang="en" translate="no">
              {phase.offer.words.map((w, i) => (
                <li key={i}>
                  <small aria-hidden="true">{i + 1}</small>
                  {w}
                </li>
              ))}
            </ol>
            <p>{t("pair.ifSame")}</p>
            {phase.at === "words" && (
              <>
                <button className="btn primary pair-wide" onClick={() => void same(phase.offer)}>
                  {t("pair.yes")}
                </button>
                <p className="pair-note">{t("pair.notSecret")}</p>
              </>
            )}
            {phase.at === "waiting" && (
              <p className="pair-status waiting" role="status">
                <span className="chat-spin" aria-hidden="true" />
                {t("pair.waiting")}
              </p>
            )}
            {phase.at === "allowed" && (
              <>
                <p className="pair-status ok" role="status">
                  <Icon name="check" />
                  {t("pair.allowed")}
                </p>
                <button className="btn primary pair-wide" onClick={() => onDone(phase.computer)}>
                  {t("pair.open")}
                </button>
              </>
            )}
            <span className="grow" />
            {phase.at !== "allowed" && (
              <button
                className="btn danger pair-wide"
                onClick={() => {
                  drop();
                  setPhase({ at: "cancelled" });
                }}
              >
                {t("pair.differ")}
              </button>
            )}
          </div>
        </div>
      );
      break;
    case "noNetwork":
      body = (
        <div className="pair-stage">
          <div className="pair-center">
            <LocalNetworkNotice text="pair.netDenied" onGranted={() => void connect(phase.way)} />
          </div>
        </div>
      );
      break;
    case "cancelled":
    case "failed":
      body = (
        <div className="pair-stage">
          <div className="pair-center">
            <h2>{t(phase.at === "failed" ? "pair.failed" : "pair.cancelled")}</h2>
            <div className="pair-trouble" role="alert">
              <p>{phase.at === "failed" ? phase.text : t("pair.cancelledWhy")}</p>
              {phase.at === "failed" && phase.help && <p>{t(phase.help)}</p>}
            </div>
            {(phase.at !== "failed" || phase.again) && (
              <button className="btn primary pair-wide" onClick={start}>
                {t("pair.retry")}
              </button>
            )}
            <button className="btn pair-wide" onClick={back}>
              {t("common.close")}
            </button>
          </div>
        </div>
      );
  }
  return (
    <div className="pair">
      {phone ? (
        <header className="topbar pair-top">
          <button className="icon-btn" data-back aria-label={t("common.back")} title={t("common.back")} onClick={back}>
            <Icon name="chevronLeft" />
          </button>
          <h1>{title}</h1>
        </header>
      ) : (
        // On a computer it stands in a window that has a title and a way out.
        offer && <p className="pair-peer">{title}</p>
      )}
      {body}
      {dialog}
    </div>
  );
}
