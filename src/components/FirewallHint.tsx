// Firewall commands to copy: allow and (collapsed) undo. The app itself changes nothing on the system.
import { useEffect, useState } from "react";
import type { HubFirewall } from "../api";
import { remoteHost } from "../api/remote";
import { useT } from "../i18n";
import { useApp } from "../state/app";
import { Icon } from "./Icon";

function Command({ text }: { text: string }) {
  const t = useT();
  const { fail, toast } = useApp();
  const copy = () => navigator.clipboard.writeText(text).then(() => toast(t("common.copied")), fail);
  return (
    <>
      <pre className="inset small cmd-block" dir="ltr">
        {text}
      </pre>
      <div>
        <button className="btn sm" onClick={() => void copy()}>
          <Icon name="copy" size={14} />
          {t("common.copy")}
        </button>
      </div>
    </>
  );
}

export function FirewallHint({
  fw,
  unknown,
  open,
}: {
  fw: HubFirewall & { port: number };
  /** What to say when the firewall could not be recognized. */
  unknown: string;
  /** Unfolded from the start; the person can still fold it. */
  open?: boolean;
}) {
  const t = useT();
  const known = fw.kind !== "unknown" && !!fw.allow;
  const label = fw.kind === "windows" ? "Windows" : fw.kind;
  return (
    <details className="sync-fold" data-testid="firewall-hint" open={open || undefined}>
      <summary>{known ? t("sync.hub.fw", { kind: label ?? "", port: fw.port }) : t("sync.hub.fwUnknown")}</summary>
      <div className="stack" style={{ gap: 8, marginTop: 10 }}>
        {known ? (
          <>
            <span className="muted small">{t("sync.hub.fwHint")}</span>
            <Command text={fw.allow!} />
            {fw.undo && (
              <details className="sync-fold">
                <summary>{t("sync.hub.fwUndo")}</summary>
                <div className="stack" style={{ gap: 8, marginTop: 8 }}>
                  <Command text={fw.undo} />
                </div>
              </details>
            )}
          </>
        ) : (
          <span className="muted small">{unknown}</span>
        )}
      </div>
    </details>
  );
}

/** Only how to take the permission back: access is off, but the port may still be open. */
export function FirewallUndo({ fw }: { fw: HubFirewall }) {
  const t = useT();
  if (!fw.undo) return null;
  return (
    <details className="sync-fold" data-testid="firewall-undo">
      <summary>{t("access.fwUndo", { port: fw.port ?? "" })}</summary>
      <div className="stack" style={{ gap: 8, marginTop: 8 }}>
        <Command text={fw.undo} />
      </div>
    </details>
  );
}

/** The firewall running on this computer, if it is one the app has commands for. `code`: for joining by a code. */
export function useFlowFirewall(port: number | null, code: boolean): (HubFirewall & { port: number }) | null {
  const [found, setFound] = useState<(HubFirewall & { port: number }) | null>(null);
  useEffect(() => {
    if (port === null) return;
    let here = true;
    // A hint only: without it the dialog still says what to check.
    remoteHost.firewall(code).then(
      (h) => here && setFound(h?.allow ? { ...h, port } : null),
      () => here && setFound(null),
    );
    return () => {
      here = false;
    };
  }, [port, code]);
  return found?.port === port ? found : null;
}
