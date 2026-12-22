// "Settings → Own agent": where the model is (a folder on this computer, or a server elsewhere), Start and Stop of the
// model on this computer, and whether the agent may change files and run commands without asking.
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useState } from "react";
import { api, type LocalConfig, type LocalInfo, type LocalStatus } from "../api";
import { useLang, useT, type Key } from "../i18n";
import { useApp } from "../state/app";
import { Icon } from "./Icon";
import { Field, NumberInput, Segmented, Toggle } from "./ui";

function mb(bytes: number): string {
  return bytes >= 1 << 30 ? `${(bytes / (1 << 30)).toFixed(1)} GB` : `${Math.round(bytes / (1 << 20))} MB`;
}

const VARIANTS: { id: string; key: Key }[] = [
  { id: "cuda", key: "local.buildCuda" },
  { id: "vulkan", key: "local.buildVulkan" },
  { id: "cpu", key: "local.buildCpu" },
];

/** The model's state in words. */
export function statusText(s: LocalStatus, t: ReturnType<typeof useT>, lang: string): string {
  switch (s.state) {
    case "stopped":
      return t("local.state.stopped");
    case "installing":
      return t("local.state.installing", { done: mb(s.done), total: s.total ? mb(s.total) : "?" });
    case "loading":
      return t("local.state.loading");
    case "ready":
      return t("local.state.ready", { model: s.model, context: s.context.toLocaleString(lang) });
    case "failed":
      return t("local.state.failed", { message: s.message });
  }
}

export function LocalAgentSettings() {
  const t = useT();
  const lang = useLang();
  const { fail } = useApp();
  const [info, setInfo] = useState<LocalInfo | null>(null);
  const [status, setStatus] = useState<LocalStatus>({ state: "stopped" });
  const [remoteModels, setRemoteModels] = useState<string[] | null>(null);
  const [key, setKey] = useState("");

  const load = useCallback(() => {
    api
      .localInfo()
      .then((i) => {
        setInfo(i);
        setStatus(i.status);
      })
      .catch(fail);
  }, [fail]);
  useEffect(() => {
    load();
    const off = listen<LocalStatus>("local-status", (e) => setStatus(e.payload));
    return () => {
      void off.then((f) => f());
    };
  }, [load]);

  if (!info) return <p className="muted">{t("common.loading")}</p>;
  const c = info.config;
  const save = (patch: Partial<LocalConfig>) => {
    const next = { ...c, ...patch };
    setInfo({ ...info, config: next });
    api.localConfigSave(next).then(load).catch(fail);
  };
  const pick = async () => {
    const dir = await openDialog({ directory: true, multiple: false, defaultPath: c.modelDir || undefined });
    if (typeof dir === "string") save({ modelDir: dir, modelFile: "" });
  };
  const busy = status.state === "loading" || status.state === "installing";
  const running = status.state === "ready" || busy;
  const variantName = (id: string) => t(VARIANTS.find((v) => v.id === id)?.key ?? "local.buildCpu");

  return (
    <div className="stack">
      <p className="muted small" style={{ margin: 0 }}>
        {t("local.intro")}
      </p>
      <Segmented
        label={t("local.source")}
        value={c.source}
        options={[
          { value: "local", label: t("local.sourceLocal") },
          { value: "remote", label: t("local.sourceRemote") },
        ]}
        onChange={(source) => save({ source })}
      />
      {c.source === "local" ? (
        <>
          <Field
            label={t("local.folder")}
            hint={c.modelDir && info.models.length === 0 ? t("local.noModels") : undefined}
          >
            <div className="row wrap">
              <code className="inset grow" style={{ padding: "8px 12px", overflowWrap: "anywhere" }}>
                {c.modelDir || "—"}
              </code>
              <button type="button" className="btn" onClick={() => void pick()} disabled={running}>
                <Icon name="folder" size={16} />
                {t("local.pickFolder")}
              </button>
            </div>
          </Field>
          {info.models.length > 1 && (
            <Field label={t("local.model")}>
              <select
                className="input"
                value={c.modelFile || info.models[0]}
                disabled={running}
                onChange={(e) => save({ modelFile: e.target.value })}
              >
                {info.models.map((m) => (
                  <option key={m} value={m}>
                    {m}
                  </option>
                ))}
              </select>
            </Field>
          )}
          <Field label={t("local.context")} hint={t("local.contextHint")}>
            <NumberInput
              label={t("local.context")}
              value={c.context}
              min={0}
              max={1048576}
              step={4096}
              width={140}
              onChange={(context) => save({ context })}
            />
          </Field>
          <div className="row wrap" style={{ gap: 10 }}>
            <span className={`flow-dot ${status.state === "ready" ? "running" : busy ? "waiting" : "idle"}`} />
            <span className="grow small" role="status" aria-live="polite">
              {statusText(status, t, lang)}
            </span>
            {running ? (
              <button className="btn" onClick={() => api.localStop().catch(fail)}>
                <Icon name="stop" size={16} />
                {t("local.stop")}
              </button>
            ) : (
              <button
                className="btn primary"
                disabled={info.models.length === 0}
                onClick={() => api.localStart().catch(fail)}
              >
                <Icon name="play" size={16} />
                {t("local.start")}
              </button>
            )}
          </div>
          {!info.installed && !running && (
            <p className="muted small" style={{ margin: 0 }}>
              {t("local.firstStart", { build: variantName(info.variant), size: mb(info.variantSize) })}
            </p>
          )}
          {status.state === "failed" && status.log.length > 0 && (
            <details>
              <summary className="small muted">{t("local.log")}</summary>
              <pre className="local-out small">{status.log.join("\n")}</pre>
            </details>
          )}
          <details>
            <summary className="small">{t("local.advanced")}</summary>
            <div className="stack" style={{ marginTop: 10 }}>
              <Field label={t("local.build")}>
                <select
                  className="input"
                  style={{ maxWidth: 320 }}
                  value={c.variant}
                  disabled={running}
                  onChange={(e) => save({ variant: e.target.value })}
                >
                  <option value="">{t("local.buildAuto", { build: variantName(info.variant) })}</option>
                  {VARIANTS.map((v) => (
                    <option key={v.id} value={v.id}>
                      {t(v.key)}
                    </option>
                  ))}
                </select>
              </Field>
              <Field label={t("local.serverPath")} hint={t("local.serverPathHint")}>
                <input
                  className="input mono"
                  value={c.serverPath}
                  disabled={running}
                  placeholder="/opt/llama.cpp/build/bin/llama-server"
                  onChange={(e) => setInfo({ ...info, config: { ...c, serverPath: e.target.value } })}
                  onBlur={() => save({})}
                />
              </Field>
              <Field label={t("local.extra")} hint={t("local.extraHint")}>
                <input
                  className="input mono"
                  value={c.extra}
                  disabled={running}
                  placeholder="--n-cpu-moe 20"
                  onChange={(e) => setInfo({ ...info, config: { ...c, extra: e.target.value } })}
                  onBlur={() => save({})}
                />
              </Field>
            </div>
          </details>
        </>
      ) : (
        <>
          <Field label={t("local.url")} hint={t("local.urlHint")}>
            <input
              className="input mono"
              value={c.remoteUrl}
              placeholder="http://192.168.1.50:8080"
              onChange={(e) => setInfo({ ...info, config: { ...c, remoteUrl: e.target.value } })}
              onBlur={() => save({})}
            />
          </Field>
          <Field label={t("local.key")} hint={info.remoteKey ? t("local.keySet") : t("local.keyHint")}>
            <div className="row">
              <input
                className="input mono grow"
                type="password"
                autoComplete="off"
                value={key}
                placeholder={info.remoteKey ? "••••••••" : ""}
                onChange={(e) => setKey(e.target.value)}
              />
              <button
                className="btn"
                disabled={!key.trim()}
                onClick={() =>
                  api
                    .localKeySet(key)
                    .then(() => {
                      setKey("");
                      load();
                    })
                    .catch(fail)
                }
              >
                {t("common.save")}
              </button>
              {info.remoteKey && (
                <button className="btn" onClick={() => api.localKeySet(null).then(load).catch(fail)}>
                  {t("common.delete")}
                </button>
              )}
            </div>
          </Field>
          <Field label={t("local.remoteModel")} hint={t("local.remoteModelHint")}>
            <div className="row">
              {remoteModels && remoteModels.length > 0 ? (
                <select
                  className="input grow"
                  value={c.remoteModel}
                  onChange={(e) => save({ remoteModel: e.target.value })}
                >
                  {!remoteModels.includes(c.remoteModel) && (
                    <option value={c.remoteModel}>{c.remoteModel || "—"}</option>
                  )}
                  {remoteModels.map((m) => (
                    <option key={m} value={m}>
                      {m}
                    </option>
                  ))}
                </select>
              ) : (
                <input
                  className="input mono grow"
                  value={c.remoteModel}
                  onChange={(e) => setInfo({ ...info, config: { ...c, remoteModel: e.target.value } })}
                  onBlur={() => save({})}
                />
              )}
              <button
                className="btn"
                disabled={!c.remoteUrl.trim()}
                onClick={() => api.localRemoteModels(c.remoteUrl).then(setRemoteModels).catch(fail)}
              >
                {t("local.loadModels")}
              </button>
            </div>
          </Field>
          <Field label={t("local.context")} hint={t("local.remoteContextHint")}>
            <NumberInput
              label={t("local.context")}
              value={c.remoteContext}
              min={4096}
              max={1048576}
              step={4096}
              width={140}
              onChange={(remoteContext) => save({ remoteContext })}
            />
          </Field>
        </>
      )}
      <Toggle
        checked={c.allowWrites}
        onChange={(allowWrites) => save({ allowWrites })}
        label={t("local.allowWrites")}
      />
      <Toggle
        checked={c.allowCommands}
        onChange={(allowCommands) => save({ allowCommands })}
        label={t("local.allowCommands")}
      />
      <p className="muted small" style={{ margin: 0 }}>
        {t("local.allowHint")}
      </p>
    </div>
  );
}
