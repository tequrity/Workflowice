// Changes during an agent session: what changed in the channel's folder since the commit the session started from,
// committed or not, plus new files. Read-only.
import { useCallback, useEffect, useState } from "react";
import type { SessionDiff as Diff } from "../api";
import { useT } from "../i18n";
import { diffLineKind, splitPatch } from "../lib/flow";
import { useApp } from "../state/app";
import { Icon } from "./Icon";

/** `read`: the changes, here or on another computer; `null` if the folder isn't in git. Must stay the same function
 *  while the channel does. Without `onClose` it is a part of a page. */
export function SessionDiff({ read, onClose }: { read: () => Promise<Diff | null>; onClose?: () => void }) {
  const t = useT();
  const { fail } = useApp();
  const [diff, setDiff] = useState<Diff | null | undefined>(undefined);
  const [open, setOpen] = useState<Set<string>>(new Set());
  const load = useCallback(
    () =>
      read()
        .then((d) => {
          setDiff(d);
          // Small diffs are expanded right away.
          const parts = d ? splitPatch(d.patch) : [];
          setOpen(new Set(parts.reduce((n, p) => n + p.lines.length, 0) <= 400 ? parts.map((p) => p.path) : []));
        })
        .catch(fail),
    [read, fail],
  );
  useEffect(() => {
    void load();
  }, [load]);

  const parts = diff ? splitPatch(diff.patch) : [];
  const toggle = (p: string) =>
    setOpen((s) => {
      const n = new Set(s);
      if (n.has(p)) n.delete(p);
      else n.add(p);
      return n;
    });
  return (
    <div className="flow-diff stack">
      <div className="row">
        <h2 className="grow" style={{ margin: 0, fontSize: "1.05em" }}>
          {t("diff.title")}
          {diff && (
            <span className="muted small">
              {" "}
              ·{" "}
              {diff.base
                ? t("diff.since", { sha: diff.base.slice(0, 7), commits: diff.commits })
                : t("diff.uncommitted")}
            </span>
          )}
        </h2>
        <button
          className="icon-btn sm"
          title={t("diff.refresh")}
          aria-label={t("diff.refresh")}
          onClick={() => void load()}
        >
          <Icon name="restore" size={16} />
        </button>
        {onClose && (
          <button className="icon-btn sm" title={t("common.close")} aria-label={t("common.close")} onClick={onClose}>
            <Icon name="x" size={16} />
          </button>
        )}
      </div>
      {diff === undefined && <p className="muted">{t("common.loading")}</p>}
      {diff === null && <p className="muted">{t("diff.noGit")}</p>}
      {diff && diff.files.length === 0 && <p className="muted">{t("diff.none")}</p>}
      {diff && diff.files.length > 0 && (
        <ul className="diff-files">
          {diff.files.map((f) => (
            <li key={f.path} className="row">
              <bdi className="grow mono-path" dir="ltr">
                {f.path}
              </bdi>
              {f.untracked ? (
                <span className="badge">{t("diff.new")}</span>
              ) : f.added === null ? (
                <span className="muted small">{t("diff.binary")}</span>
              ) : (
                <span className="tabular small">
                  <span className="diff-add">+{f.added}</span> <span className="diff-del">−{f.removed}</span>
                </span>
              )}
            </li>
          ))}
        </ul>
      )}
      {parts.map((p) => (
        <section key={p.path} className="diff-file">
          <button className="diff-file-head row" onClick={() => toggle(p.path)} aria-expanded={open.has(p.path)}>
            <Icon name={open.has(p.path) ? "chevronDown" : "chevronRight"} size={14} />
            <bdi dir="ltr">{p.path}</bdi>
          </button>
          {open.has(p.path) && (
            <pre className="diff-body">
              {p.lines.map((l, i) => (
                <div key={i} className={`diff-${diffLineKind(l)}`}>
                  {l || " "}
                </div>
              ))}
            </pre>
          )}
        </section>
      ))}
      {diff?.truncated && <p className="muted small">{t("diff.truncated")}</p>}
    </div>
  );
}
