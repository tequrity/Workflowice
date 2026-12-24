// Pieces both agent chats draw with (the own agent's and a CLI agent's channel chat): Markdown answers and diffs.
import { useMemo, type ReactNode } from "react";
import { renderMarkdown } from "../lib/markdown";
import { Icon, type IconName } from "./Icon";

/** A diff line's look: added, removed, a hunk header or context. */
export function diffClass(line: string): string {
  if (line.startsWith("+++") || line.startsWith("---")) return "hunk";
  if (line.startsWith("+")) return "add";
  if (line.startsWith("-")) return "del";
  if (line.startsWith("@@")) return "hunk";
  return "";
}

export function Diff({ text }: { text: string }) {
  return (
    <pre className="local-diff">
      {text
        .split("\n")
        // A new file's diff has header lines without names: they say nothing.
        .filter((l) => !/^(---|\+\+\+) ?$/.test(l))
        .map((l, i) => (
          <div key={i} className={diffClass(l)}>
            {l || " "}
          </div>
        ))}
    </pre>
  );
}

/** One action of an agent: icon, what it did and on what; its output or diff opens under it. */
export function ActionRow({
  icon,
  what,
  detail,
  running,
  failed,
  failedLabel,
  runningLabel,
  open,
  children,
}: {
  icon: IconName;
  what: string;
  detail?: string;
  running?: boolean;
  failed?: boolean;
  failedLabel?: string;
  runningLabel?: string;
  open?: boolean;
  children?: ReactNode;
}) {
  const head = (
    <>
      <Icon name={icon} size={15} />
      <span className="chat-act-what">{what}</span>
      {detail && <code className="chat-act-detail">{detail}</code>}
      {running && <span className="chat-spin sm" role="status" aria-label={runningLabel} />}
      {failed && <span className="chat-act-failed">{failedLabel}</span>}
    </>
  );
  const cls = `chat-act${failed ? " failed" : ""}`;
  if (!children) return <div className={cls}>{head}</div>;
  return (
    <details className={cls} open={open}>
      <summary>{head}</summary>
      {children}
    </details>
  );
}

export function Markdown({ text }: { text: string }) {
  const html = useMemo(() => renderMarkdown(text), [text]);
  return <div className="local-md" dangerouslySetInnerHTML={{ __html: html }} />;
}
