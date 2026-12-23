// "Settings → Own agent → Conversation sync": the own agent's conversations go directly between the person's own
// computers (no sync server, no relay). Computers of one sync vault find each other on the network by themselves;
// any other joins once with a code shown on one of them. Typed addresses are for computers in the person's own VPN.
import { useCallback, useEffect, useState } from "react";
import { api, type LocalPeer, type LocalPeers } from "../api";
import { useLang, useT } from "../i18n";
import { useApp } from "../state/app";
import { Icon } from "./Icon";
import { Confirm, Field, Toggle } from "./ui";

function PeerRow({ p, onChanged }: { p: LocalPeer; onChanged: () => void }) {
  const t = useT();
  const lang = useLang();
  const { fail } = useApp();
  const [addr, setAddr] = useState(p.addr);
  const [forgetting, setForgetting] = useState(false);
  const time = p.lastSync
    ? new Date(p.lastSync).toLocaleString(lang, { dateStyle: "short", timeStyle: "short" })
    : null;
  return (
    <div className="local-peer stack" style={{ gap: 6 }}>
      <div className="row" style={{ gap: 8 }}>
        <span className={`local-dot ${p.online ? "ok" : ""}`} aria-hidden />
        <strong className="grow">{p.name || p.id.slice(0, 8)}</strong>
        <span className="muted small">
          {p.online ? t("local.sync.online") : t("local.sync.away")}
          {time && ` · ${t("local.sync.synced", { time })}`}
        </span>
        <button className="btn sm" onClick={() => setForgetting(true)}>
          {t("local.sync.forget")}
        </button>
      </div>
      <div className="row" style={{ gap: 8 }}>
        <input
          className="input mono grow"
          value={addr}
          aria-label={t("local.sync.address")}
          placeholder={t("local.sync.addressHint")}
          onChange={(e) => setAddr(e.target.value)}
        />
        <button
          className="btn sm"
          disabled={addr.trim() === p.addr}
          onClick={() => api.localPeerAddress(p.id, addr).then(onChanged).catch(fail)}
        >
          {t("local.sync.saveAddress")}
        </button>
      </div>
      {forgetting && (
        <Confirm
          danger
          text={t("local.sync.forgetConfirm", { name: p.name || p.id.slice(0, 8) })}
          yesLabel={t("local.sync.forget")}
          onNo={() => setForgetting(false)}
          onYes={() => {
            setForgetting(false);
            api.localPeerForget(p.id).then(onChanged).catch(fail);
          }}
        />
      )}
    </div>
  );
}

export function LocalSyncSettings() {
  const t = useT();
  const { fail } = useApp();
  const [v, setV] = useState<LocalPeers | null>(null);
  const [joining, setJoining] = useState(false);
  const [code, setCode] = useState("");
  const [address, setAddress] = useState("");
  const [waiting, setWaiting] = useState(false);
  const [joined, setJoined] = useState("");

  const load = useCallback(() => {
    api
      .localPeers()
      .then(setV)
      .catch(() => {});
  }, []);
  useEffect(() => {
    load();
    const timer = window.setInterval(load, 5000);
    return () => window.clearInterval(timer);
  }, [load]);

  if (!v) return null;
  const join = () => {
    setWaiting(true);
    setJoined("");
    api
      .localPairJoin(code, address.trim() || null)
      .then((name) => {
        setJoined(name);
        setJoining(false);
        setCode("");
        setAddress("");
        load();
      })
      .catch(fail)
      .finally(() => setWaiting(false));
  };

  return (
    <div className="stack">
      <Toggle
        checked={v.on}
        onChange={(on) => api.localPeersOn(on).then(setV).catch(fail)}
        label={t("local.sync.on")}
      />
      <p className="muted small" style={{ margin: 0 }}>
        {t("local.sync.hint")}
      </p>
      {v.on && (
        <>
          {!v.discovery && (
            <p className="flow-note small" role="status">
              {t("local.sync.noDiscovery")}
            </p>
          )}
          {v.peers.length === 0 ? (
            <p className="muted small" style={{ margin: 0 }}>
              {t("local.sync.none")}
            </p>
          ) : (
            <div className="stack local-peers">
              {v.peers.map((p) => (
                <PeerRow key={p.id + p.addr} p={p} onChanged={load} />
              ))}
            </div>
          )}
          {joined && (
            <p className="small" role="status" style={{ margin: 0 }}>
              <Icon name="check" size={14} /> {t("local.sync.joined", { name: joined })}
            </p>
          )}
          {v.code ? (
            <div className="local-code stack" style={{ gap: 6 }}>
              <span className="small">{t("local.sync.codeLabel")}</span>
              <code className="local-code-value">{v.code}</code>
              <span className="muted small">{t("local.sync.codeHint")}</span>
              <div className="row">
                <button className="btn sm" onClick={() => api.localPairCancel().then(load).catch(fail)}>
                  {t("common.cancel")}
                </button>
              </div>
            </div>
          ) : joining ? (
            <div className="stack">
              <Field label={t("local.sync.codeField")}>
                <input
                  className="input mono"
                  value={code}
                  autoFocus
                  placeholder="XXXXX-XXXXX"
                  maxLength={16}
                  onChange={(e) => setCode(e.target.value)}
                />
              </Field>
              <Field label={t("local.sync.peerAddress")} hint={t("local.sync.peerAddressHint")}>
                <input
                  className="input mono"
                  value={address}
                  placeholder="10.0.0.5"
                  onChange={(e) => setAddress(e.target.value)}
                />
              </Field>
              <div className="row" style={{ gap: 8 }}>
                <button
                  className="btn primary"
                  disabled={waiting || code.replace(/[^a-z0-9]/gi, "").length < 10}
                  onClick={join}
                >
                  {waiting ? t("local.sync.searching") : t("local.sync.join")}
                </button>
                <button className="btn" disabled={waiting} onClick={() => setJoining(false)}>
                  {t("common.cancel")}
                </button>
              </div>
            </div>
          ) : (
            <div className="row" style={{ gap: 8, flexWrap: "wrap" }}>
              <button className="btn" onClick={() => api.localPairStart().then(load).catch(fail)}>
                <Icon name="plus" size={15} />
                {t("local.sync.connect")}
              </button>
              <button className="btn" onClick={() => setJoining(true)}>
                {t("local.sync.enter")}
              </button>
            </div>
          )}
          {v.addresses.length > 0 && (
            <p className="muted small" style={{ margin: 0 }}>
              {t("local.sync.thisAddress", { list: v.addresses.join(", ") })}
            </p>
          )}
        </>
      )}
    </div>
  );
}
