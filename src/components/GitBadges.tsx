// Git badges: branch, uncommitted changes, and each remote separately: ✓ all pushed, ↑ something to push,
// ↓ the remote is newer, ⚠ the remote did not respond.
import { useT } from "../i18n";
import { remoteBadge, worstTone, type RemoteBadge } from "../lib/flow";
import type { GitState } from "../api";
import { gitOf } from "../lib/gitStore";

const MARK: Record<RemoteBadge["tone"], string> = { ok: "✓", push: "↑", pull: "↓", off: "⚠", wait: "…" };

function useLines() {
  const t = useT();
  return (b: RemoteBadge): string => {
    if (b.tone === "off") return t("git.remoteOff", { name: b.name, reason: b.reason ?? "" });
    const parts: string[] = [];
    if (b.newBranch) parts.push(t("git.newBranch"));
    else if (b.ahead > 0) parts.push(t("git.ahead", { n: b.ahead }));
    if (b.tags.length)
      parts.push(t("git.tags", { tags: b.tags.slice(-5).join(", ") + (b.tags.length > 5 ? " …" : "") }));
    if (b.tone === "pull") parts.push(t("git.behind"));
    if (!parts.length) parts.push(t("git.synced"));
    return `${b.name}: ${parts.join("; ")}`;
  };
}

/** Full explanation for the tooltip. */
function useTitle() {
  const t = useT();
  const line = useLines();
  return (state: GitState | undefined): string => {
    const l = state?.local;
    if (!l) return "";
    const out = [t("git.branch", { branch: l.branch ?? "?" })];
    out.push(
      l.changed + l.untracked > 0 ? t("git.dirty", { changed: l.changed, untracked: l.untracked }) : t("git.clean"),
    );
    const rs = state?.remotes;
    if (rs) out.push(...(rs.length ? rs.map((r) => line(remoteBadge(r))) : [t("git.noRemotes")]));
    else out.push(t("git.checking"));
    return out.join("\n");
  };
}

/** Badge row for a channel: branch, uncommitted changes, each remote by name. */
export function GitLine({ dir, full }: { dir: string; full?: boolean }) {
  const e = gitOf(dir);
  return <GitChips state={e?.state} checking={!!e?.checking} full={full} />;
}

/** The same row for a state from anywhere (another computer's folder too). */
export function GitChips({ state, checking, full }: { state?: GitState; checking: boolean; full?: boolean }) {
  const t = useT();
  const title = useTitle();
  const l = state?.local;
  if (!l) return null;
  const dirty = l.changed + l.untracked;
  const badges = (state?.remotes ?? []).map(remoteBadge);
  return (
    <span className="git-line" title={title(state)}>
      {full && <span className="git-chip">⎇ {l.branch}</span>}
      {dirty > 0 && (
        <span className="git-chip dirty" aria-label={t("git.dirty", { changed: l.changed, untracked: l.untracked })}>
          ✎{dirty}
        </span>
      )}
      {badges.map((b) => (
        <span key={b.name} className={`git-chip ${b.tone}`}>
          {b.name} {MARK[b.tone]}
          {b.tone === "push" && b.ahead > 0 ? b.ahead : ""}
          {b.tags.length ? ` ${t("git.tagShort")}` : ""}
        </span>
      ))}
      {checking && (
        <span className="git-chip wait" aria-label={t("git.checking")}>
          …
        </span>
      )}
    </span>
  );
}

/** Compact badge next to a project (just one, so it does not eat the name): the worst of "uncommitted" and remote states. */
export function GitDot({ dir }: { dir: string }) {
  const title = useTitle();
  const e = gitOf(dir);
  const l = e?.state?.local;
  if (!l) return null;
  const tone = worstTone((e?.state?.remotes ?? []).map(remoteBadge));
  const dirty = l.changed + l.untracked;
  if (!tone && !dirty) return null;
  const cls = tone === "push" || tone === "off" || !dirty ? tone : "dirty";
  return (
    <span className={`git-chip ${cls}`} title={title(e?.state)}>
      {cls === "dirty" ? "✎" : MARK[tone!]}
    </span>
  );
}
