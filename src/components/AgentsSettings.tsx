// "Settings → Agents" and conversation logs: whether an agent is installed, whether it is logged in (only checks
// that the credentials file exists), API key, and official installation through a Flow channel.
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { useCallback, useEffect, useState } from "react";
import { api, type AgentStatus, type ClaudeDir } from "../api";
import { useT } from "../i18n";
import { AUTOSTART_KEY, logSettings } from "../lib/flow";
import { useApp } from "../state/app";
import { Icon } from "./Icon";
import { Field, Modal, NumberInput, Segmented, Toggle } from "./ui";

function Badge({ ok, children }: { ok: boolean | null; children: React.ReactNode }) {
  const color = ok === null ? "var(--muted)" : ok ? "var(--ok)" : "var(--warn)";
  return (
    <span className="agent-badge" style={{ color, borderColor: color }}>
      {children}
    </span>
  );
}

function KeyDialog({ agent, onClose, onSaved }: { agent: AgentStatus; onClose: () => void; onSaved: () => void }) {
  const t = useT();
  const { fail } = useApp();
  const [key, setKey] = useState("");
  const save = (value: string | null) =>
    api
      .flowAgentKeySet(agent.id, value)
      .then(() => {
        onSaved();
        onClose();
      })
      .catch(fail);
  return (
    <Modal
      title={t("agents.keyTitle", { name: agent.name })}
      onClose={onClose}
      footer={
        <>
          {agent.hasKey && (
            <button className="btn danger" style={{ marginInlineEnd: "auto" }} onClick={() => save(null)}>
              {t("agents.keyRemove")}
            </button>
          )}
          <button className="btn" onClick={onClose}>
            {t("common.cancel")}
          </button>
          <button className="btn primary" disabled={!key.trim()} onClick={() => save(key)}>
            {t("common.save")}
          </button>
        </>
      }
    >
      <form
        className="stack"
        onSubmit={(e) => {
          e.preventDefault();
          if (key.trim()) void save(key);
        }}
      >
        <Field label={t("agents.key")} hint={t("agents.keyHint", { env: agent.keyEnv ?? "" })}>
          <input
            className="input mono"
            type="password"
            autoComplete="off"
            value={key}
            onChange={(e) => setKey(e.target.value)}
            placeholder={agent.hasKey ? "••••••••" : ""}
          />
        </Field>
      </form>
    </Modal>
  );
}

function InstallDialog({ agent, onClose }: { agent: AgentStatus; onClose: () => void }) {
  const t = useT();
  const { fail, setPage } = useApp();
  const go = async () => {
    try {
      const ch = await api.flowAgentInstall(agent.id);
      sessionStorage.setItem(AUTOSTART_KEY, String(ch.id));
      onClose();
      setPage("flow");
    } catch (e) {
      fail(e);
    }
  };
  return (
    <Modal
      title={t("agents.installTitle", { name: agent.name })}
      onClose={onClose}
      footer={
        <>
          <button className="btn" onClick={onClose}>
            {t("common.cancel")}
          </button>
          <button className="btn primary" onClick={() => void go()}>
            {t("agents.installGo")}
          </button>
        </>
      }
    >
      <div className="stack">
        <p style={{ margin: 0 }}>{t("agents.installPlan")}</p>
        <code className="inset" style={{ padding: "8px 12px", overflowWrap: "anywhere" }}>
          {agent.install}
        </code>
        <p className="muted small" style={{ margin: 0 }}>
          {t("agents.installWhere")}
        </p>
      </div>
    </Modal>
  );
}

export function AgentsSettings() {
  const t = useT();
  const { settings, setSetting, fail } = useApp();
  const [list, setList] = useState<AgentStatus[] | null>(null);
  const [keyFor, setKeyFor] = useState<AgentStatus | null>(null);
  const [installFor, setInstallFor] = useState<AgentStatus | null>(null);
  const load = useCallback(() => api.flowAgentsStatus().then(setList).catch(fail), [fail]);
  useEffect(() => {
    void load();
  }, [load]);
  if (!list) return <p className="muted">{t("agents.checking")}</p>;
  return (
    <div className="stack">
      <p className="muted small" style={{ margin: 0 }}>
        {t("agents.intro")}
      </p>
      {list.map((a) => (
        <div key={a.id} className="content-card agent-card">
          <div className="row wrap" style={{ gap: 8 }}>
            <strong className="grow">{a.name}</strong>
            {a.path ? (
              <Badge ok>{t("agents.installed", { version: a.version ?? "?" })}</Badge>
            ) : (
              <Badge ok={false}>{t("agents.notInstalled")}</Badge>
            )}
            {a.path &&
              (a.signedIn === null ? (
                <Badge ok={null}>{t("agents.signInUnknown")}</Badge>
              ) : a.signedIn ? (
                <Badge ok>{t("agents.signedIn")}</Badge>
              ) : (
                <Badge ok={false}>{t("agents.notSignedIn")}</Badge>
              ))}
            {a.hasKey && <Badge ok>{t("agents.hasKey")}</Badge>}
          </div>
          {a.path && <p className="muted small mono-path">{a.path}</p>}
          {a.path && a.signedIn === false && !a.hasKey && (
            <p className="small" style={{ margin: 0 }}>
              {t("agents.signInHint")}
            </p>
          )}
          {/* Only Claude Code is ever started with such a flag; the other agents run with their own defaults. */}
          {a.id === "claude" && (
            <Toggle
              checked={settings.flowClaudeSkipPermissions === true}
              label={t("agents.skipPermissions")}
              hint={<span style={{ color: "var(--warn)" }}>{t("agents.skipPermissionsWarn")}</span>}
              onChange={(v) => setSetting("flowClaudeSkipPermissions", v).catch(fail)}
            />
          )}
          <div className="row wrap">
            {!a.path && a.install && !a.missing && (
              <button className="btn sm primary" onClick={() => setInstallFor(a)}>
                <Icon name="download" size={15} />
                {t("agents.install")}
              </button>
            )}
            {!a.path && a.missing && <span className="muted small">{t("agents.needs", { what: a.missing })}</span>}
            {!a.path && !a.install && <span className="muted small">{t("agents.manual")}</span>}
            {a.keyEnv && (
              <button className="btn sm" onClick={() => setKeyFor(a)}>
                <Icon name="lock" size={15} />
                {a.hasKey ? t("agents.keyChange") : t("agents.keyAdd")}
              </button>
            )}
          </div>
        </div>
      ))}
      <button
        className="btn sm"
        style={{ alignSelf: "flex-start" }}
        onClick={() => {
          setList(null);
          void load();
        }}
      >
        <Icon name="restore" size={15} />
        {t("agents.recheck")}
      </button>
      {keyFor && <KeyDialog agent={keyFor} onClose={() => setKeyFor(null)} onSaved={() => void load()} />}
      {installFor && <InstallDialog agent={installFor} onClose={() => setInstallFor(null)} />}
    </div>
  );
}

/** Claude Code folder: Claude's cache, logs, login and conversations, e.g. on a private removable drive. */
export function ClaudeDirSettings() {
  const t = useT();
  const { settings, setSetting, fail } = useApp();
  const [info, setInfo] = useState<ClaudeDir | null>(null);
  const chosen = typeof settings.flowClaudeDir === "string" ? settings.flowClaudeDir : "";
  useEffect(() => {
    api.flowClaudeDir().then(setInfo).catch(fail);
  }, [chosen, fail]);
  const pick = async () => {
    const dir = await openDialog({ directory: true, multiple: false, defaultPath: info?.effective || undefined });
    if (typeof dir === "string") await setSetting("flowClaudeDir", dir).catch(fail);
  };
  return (
    <div className="stack">
      <Field label={t("claudeDir.label")} hint={t("claudeDir.hint")}>
        <div className="row wrap">
          <code className="inset" style={{ padding: "8px 12px", overflowWrap: "anywhere", flex: "1 1 260px" }}>
            {info?.effective || "—"}
            {!chosen && info ? ` · ${t("claudeDir.system")}` : ""}
          </code>
          <button className="btn" onClick={() => void pick()}>
            {t("claudeDir.change")}
          </button>
          {chosen && (
            <button className="btn" onClick={() => void setSetting("flowClaudeDir", "").catch(fail)}>
              {t("claudeDir.reset")}
            </button>
          )}
        </div>
      </Field>
      {info && info.effective && !info.available && (
        <p role="alert" style={{ margin: 0, color: "var(--warn)" }}>
          {t(chosen ? "claudeDir.missing" : "claudeDir.missingDefault")}
        </p>
      )}
      <p className="muted" style={{ margin: 0 }}>
        {t("claudeDir.sync")}
      </p>
    </div>
  );
}

/** Conversation logs: folder (with a warning that they are not encrypted) and rotation. */
export function FlowLogsSettings() {
  const t = useT();
  const { settings, setSetting, fail } = useApp();
  const ls = logSettings(settings.flowLogs);
  const [confirmDir, setConfirmDir] = useState<string | null>(null);
  const save = (patch: Partial<typeof ls>) => setSetting("flowLogs", { ...ls, ...patch }).catch(fail);
  const pick = async () => {
    const dir = await openDialog({ directory: true, multiple: false, defaultPath: ls.dir || undefined });
    if (typeof dir === "string") setConfirmDir(dir);
  };
  const num = (label: string, value: number, key: "keepDays" | "maxMb" | "maxFiles") => (
    <Field label={label} hint={t("logs.zero")}>
      <NumberInput
        value={value}
        min={0}
        width={140}
        label={label}
        onChange={(n) => void save({ [key]: Math.floor(n) })}
      />
    </Field>
  );
  return (
    <div className="stack">
      <Field label={t("logs.dir")} hint={t("logs.dirHint")}>
        <div className="row wrap">
          <code className="inset" style={{ padding: "8px 12px", overflowWrap: "anywhere", flex: "1 1 260px" }}>
            {ls.dir || t("logs.off")}
          </code>
          <button className="btn" onClick={() => void pick()}>
            {ls.dir ? t("logs.change") : t("logs.enable")}
          </button>
          {ls.dir && (
            <button className="btn" onClick={() => api.flowLogsOpen().catch(fail)}>
              <Icon name="external" size={15} />
              {t("logs.open")}
            </button>
          )}
          {ls.dir && (
            <button className="btn" onClick={() => void save({ dir: "" })}>
              {t("logs.disable")}
            </button>
          )}
        </div>
      </Field>
      {ls.dir && (
        <>
          <div className="row wrap" style={{ gap: 16, alignItems: "flex-start" }}>
            {num(t("logs.keepDays"), ls.keepDays, "keepDays")}
            {num(t("logs.maxMb"), ls.maxMb, "maxMb")}
            {num(t("logs.maxFiles"), ls.maxFiles, "maxFiles")}
          </div>
          <div className="field" style={{ alignItems: "flex-start" }}>
            <span>{t("logs.action")}</span>
            <Segmented
              label={t("logs.action")}
              value={ls.action}
              onChange={(v) => void save({ action: v })}
              options={[
                { value: "delete", label: t("logs.delete") },
                { value: "compress", label: t("logs.compress") },
              ]}
            />
          </div>
        </>
      )}
      {confirmDir && (
        <Modal
          title={t("logs.warnTitle")}
          onClose={() => setConfirmDir(null)}
          footer={
            <>
              <button className="btn" onClick={() => setConfirmDir(null)}>
                {t("common.cancel")}
              </button>
              <button
                className="btn primary"
                onClick={() => {
                  void save({ dir: confirmDir });
                  setConfirmDir(null);
                }}
              >
                {t("logs.warnYes")}
              </button>
            </>
          }
        >
          <p style={{ margin: 0 }}>{t("logs.warn", { dir: confirmDir })}</p>
        </Modal>
      )}
    </div>
  );
}
