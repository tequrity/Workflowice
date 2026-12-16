// Sync in the UI: which screens to refresh when remote changes arrive, and how to describe the status.
import { localeOf } from "../i18n";
import type { Checked, SyncView } from "../api";

/** Parts of the data that screens reload separately. */
export type Rev = "messages" | "marks" | "events" | "attachments" | "tasks" | "report" | "notes" | "notesSearch";

/** Tables changed by remote changes -> what to reload on screens. */
const BY_TABLE: Record<string, Rev[]> = {
  event_series: ["events", "marks"],
  events: ["events", "marks"],
  event_reminders: ["events"],
  event_comments: ["events"],
  messages: ["messages", "marks", "report"],
  notes: ["notes"],
  note_versions: ["notes"],
  attachments: ["attachments", "messages"],
  tasks: ["tasks", "messages", "marks", "report"],
  task_intervals: ["tasks", "report"],
  process_steps: ["messages", "report"],
  reports: ["report"],
  report_versions: ["report"],
};

export function revsForTables(tables: string[]): Rev[] {
  const out = new Set<Rev>();
  for (const t of tables) for (const r of BY_TABLE[t] ?? []) out.add(r);
  return [...out];
}

/** Translation key for the status line. */
export function statusKey(
  v: Pick<SyncView, "connected" | "state">,
):
  | "sync.st.off"
  | "sync.st.needsKey"
  | "sync.st.syncing"
  | "sync.st.ok"
  | "sync.st.offline"
  | "sync.st.error"
  | "sync.st.waiting" {
  if (!v.connected) return "sync.st.off";
  switch (v.state) {
    case "needsKey":
      return "sync.st.needsKey";
    case "syncing":
      return "sync.st.syncing";
    case "ok":
      return "sync.st.ok";
    case "offline":
      return "sync.st.offline";
    case "error":
      return "sync.st.error";
    default:
      return "sync.st.waiting";
  }
}

/** "just now", "5 min ago", "2 h ago", then a date. */
export function ago(at: number | null, now: number, lang: string): string {
  if (!at) return "";
  const s = Math.max(0, Math.round((now - at) / 1000));
  const en = lang === "en";
  const own = lang === "uk" || en;
  // Other languages use Intl.RelativeTimeFormat: "vor 5 Min.", "5分钟前".
  const rel = own ? null : new Intl.RelativeTimeFormat(localeOf(lang), { style: "short", numeric: "auto" });
  if (s < 60) return rel ? rel.format(0, "second") : en ? "just now" : "щойно";
  const m = Math.round(s / 60);
  if (m < 60) return rel ? rel.format(-m, "minute") : en ? `${m} min ago` : `${m} хв тому`;
  const h = Math.round(m / 60);
  if (h < 24) return rel ? rel.format(-h, "hour") : en ? `${h} h ago` : `${h} год тому`;
  return new Date(at).toLocaleDateString(localeOf(lang), {
    day: "numeric",
    month: "short",
    hour: "2-digit",
    minute: "2-digit",
  });
}

/** What was pasted: a server string, another device's QR code, or something else. */
export function linkKind(text: string): "server" | "pair" | null {
  const s = text.replace(/\s+/g, "");
  if (s.startsWith("wfsync1p:")) return "pair";
  if (s.startsWith("wfsync1:")) return "server";
  return null;
}

/** Overall verdict on "why the desktop is unreachable" from address checks: the most specific reason wins over
 *  silence on other addresses (a remote address being down is normal if the home address says "revoked"). */
export type Verdict = "ok" | "cert" | "denied" | "forbidden" | "refused" | "other" | "away";

export function diagnosisVerdict(list: Checked[]): Verdict {
  const has = (k: Checked["result"]["kind"]) => list.some((c) => c.result.kind === k);
  for (const k of ["ok", "cert", "denied", "forbidden", "refused", "other"] as const) if (has(k)) return k;
  return "away";
}
