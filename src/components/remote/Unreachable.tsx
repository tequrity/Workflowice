// A computer that can't be shown now: being connected, not on the network, or it doesn't let this device in.
import { useState } from "react";
import { useLang, useT } from "../../i18n";
import { retryComputer, type Station } from "../../lib/remoteStore";
import { when } from "../FlowSessions";
import { Icon } from "../Icon";

export function Unreachable({ station, onHere }: { station: Station; onHere?: () => void }) {
  const t = useT();
  const lang = useLang();
  const [busy, setBusy] = useState(false);
  const { name, lastSeen, id } = station.computer;
  if (station.contact === "connecting")
    return (
      <div className="offbox" role="status">
        <p className="row">
          <span className="chat-spin" aria-hidden />
          <span className="grow">{t("remote.connecting", { name })}</span>
        </p>
      </div>
    );
  const closed = station.contact === "closed";
  return (
    <div className="offbox">
      <h2>{t(closed ? "remote.closedTitle" : "remote.offTitle", { name })}</h2>
      {closed ? (
        <p>{station.error ?? t("remote.closedBody")}</p>
      ) : (
        <>
          <p>
            {lastSeen ? `${t("remote.lastSeen", { when: when(lastSeen, lang) })} ` : ""}
            {t("remote.offAuto")}
          </p>
          <ul>
            <li>{t("remote.offOn")}</li>
            <li>{t("remote.offProfile")}</li>
            <li>{t("remote.offNetwork")}</li>
          </ul>
        </>
      )}
      <div className="row wrap">
        {onHere && (
          <button className="btn primary" onClick={onHere}>
            {t("remote.toHere")}
          </button>
        )}
        <button
          className="btn"
          disabled={busy}
          onClick={() => {
            setBusy(true);
            void retryComputer(id).finally(() => setBusy(false));
          }}
        >
          <Icon name="sync" size={15} />
          {t("remote.retry")}
        </button>
      </div>
    </div>
  );
}

/** What this device calls the state of a computer, in a few words. */
export function useContactWord() {
  const t = useT();
  const lang = useLang();
  return (s: Station): string => {
    switch (s.contact) {
      case "online":
        return s.level === "view" ? `${t("remote.online")} · ${t("remote.viewWord")}` : t("remote.online");
      case "connecting":
      case "waiting":
        return t("remote.connectingShort");
      case "confirm":
        return t("remote.needsConfirm");
      case "closed":
        return t("remote.noAccess");
      default:
        return s.computer.lastSeen
          ? `${t("remote.offline")} · ${when(s.computer.lastSeen, lang)}`
          : t("remote.offline");
    }
  };
}

export const contactDot = (s: Station): string =>
  s.contact === "online" ? "running" : s.contact === "waiting" || s.contact === "connecting" ? "recon" : "off";
