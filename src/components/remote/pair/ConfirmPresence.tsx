// The locked screen of a computer on the phone: the computer lets the phone in only after the person has confirmed that
// it is them. Nothing of the conversation is here, only grey bars in its place.
import { useEffect, useState } from "react";
import { errorCode, errorMessage } from "../../../api";
import type { PresenceState, RemoteComputer } from "../../../api/remote";
import { isolate, useT } from "../../../i18n";
import { confirmPresence, PRESENCE_TEXT, presenceState, type Presence } from "../../../lib/presence";
import { Icon } from "../../Icon";

export function ConfirmPresence({
  computer,
  onConfirmed,
  onAddAgain,
}: {
  computer: Pick<RemoteComputer, "id" | "name">;
  /** The computer is open for this phone now. */
  onConfirmed: () => void;
  /** Only pairing anew helps: open `AddComputer`. */
  onAddAgain: () => void;
}) {
  const t = useT();
  const [state, setState] = useState<PresenceState | null>(null);
  const [asking, setAsking] = useState(false);
  const [last, setLast] = useState<Presence | null>(null);

  // Again after a visit to Android settings: that is where a screen lock or a fingerprint is added.
  useEffect(() => {
    let live = true;
    const look = () => {
      if (document.visibilityState === "hidden") return;
      presenceState().then(
        (s) => live && setState(s),
        () => {},
      );
    };
    look();
    document.addEventListener("visibilitychange", look);
    return () => {
      live = false;
      document.removeEventListener("visibilitychange", look);
    };
  }, []);

  const confirm = async () => {
    setAsking(true);
    setLast(null);
    const p = await confirmPresence(computer.id);
    setAsking(false);
    if (p.end === "confirmed") onConfirmed();
    else setLast(p);
  };

  const problem = last && last.end !== "error" ? last.end : (state?.problem ?? null);
  const text = problem && PRESENCE_TEXT[problem];
  const addAgain = problem === "keyLost" || problem === "rejected";
  return (
    <div className="pair-stage">
      <div className="pair-skeleton" aria-hidden="true">
        <i style={{ width: "62%", marginInlineStart: "auto" }} />
        <i style={{ width: "40%", marginInlineStart: "auto" }} />
        <i />
        <i style={{ width: "80%" }} />
      </div>
      <div className="pair-center pair-lock">
        <div className="pair-emblem">
          <Icon name="fingerprint" size={46} />
        </div>
        <h2>{t("pair.lockTitle", { name: isolate(computer.name) })}</h2>
        <p>{t(state?.code === false ? "pair.lockFinger" : "pair.lockText")}</p>
        {last?.end === "error" ? (
          <div className="pair-trouble" role="alert">
            <p>{errorMessage(last.error)}</p>
            {errorCode(last.error) === "remote_offline" && <p>{t("pair.helpOffline")}</p>}
          </div>
        ) : (
          text && (
            <div className="pair-trouble" role="alert">
              <p>{t(text)}</p>
            </div>
          )
        )}
        {problem !== "keyLost" && (
          <button className="btn primary pair-wide" disabled={asking} onClick={() => void confirm()}>
            <Icon name="fingerprint" size={20} />
            {t("pair.confirm")}
          </button>
        )}
        {addAgain && (
          <button className={`btn pair-wide${problem === "keyLost" ? " primary" : ""}`} onClick={onAddAgain}>
            {t("pair.add")}
          </button>
        )}
        <p className="pair-note">{t("pair.asks")}</p>
      </div>
    </div>
  );
}
