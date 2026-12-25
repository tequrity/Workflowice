// In the top card of every page: a device asks to be let in, and who is connected to this computer's Flow right now.
import { remoteHost } from "../api/remote";
import { isolate, useT } from "../i18n";
import { connectedDevices, openAccessSettings, useRemoteAccess, waitingRequest } from "../lib/remoteAccess";
import { useApp } from "../state/app";
import { Icon } from "./Icon";
import { usePopover } from "./ui";

export function AccessChips() {
  const t = useT();
  const { setPage, fail } = useApp();
  const access = useRemoteAccess();
  const { open, setOpen, ref } = usePopover();
  const waiting = waitingRequest(access);
  const here = connectedDevices(access.state);
  const name = (d: { name: string }) => isolate(d.name || t("access.unknown"));
  const settings = () => {
    setOpen(false);
    openAccessSettings(setPage);
  };
  return (
    <>
      {waiting && (
        <button className="access-chip ask" onClick={settings}>
          <i aria-hidden />
          <span>{t("access.chipRequest", { n: 1 })}</span>
        </button>
      )}
      {here.length > 0 && (
        <div className="access-chip-wrap" ref={ref}>
          <button className="access-chip" aria-expanded={open} onClick={() => setOpen(!open)}>
            <i aria-hidden />
            <span>{t("access.chipConnected", { names: here.map(name).join(", ") })}</span>
          </button>
          {open && (
            <div className="popover raised access-pop">
              {here.map((d) => (
                <b key={d.id}>{t(d.level === "control" ? "access.controls" : "access.watches", { name: name(d) })}</b>
              ))}
              <button
                className="btn danger"
                onClick={() => {
                  setOpen(false);
                  remoteHost.disconnectAll().catch(fail);
                }}
              >
                <span aria-hidden>
                  <Icon name="x" size={15} />
                </span>
                {t("access.cut")}
              </button>
              <span className="small muted">{t("access.cutNote")}</span>
              <button className="btn sm" onClick={settings}>
                {t("access.openSettings")}
              </button>
            </div>
          )}
        </div>
      )}
    </>
  );
}
