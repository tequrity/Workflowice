// Read-only agent conversation: opened from search at the matching message, with matches highlighted.
import { useEffect, useRef, useState } from "react";
import type { Conversation } from "../api";
import { useT } from "../i18n";
import { baseName, shortWhen } from "../lib/flow";
import { useApp } from "../state/app";
import { Icon } from "./Icon";

/** Text with highlighted matches (case-insensitive). */
function Highlight({ text, query }: { text: string; query: string }) {
  if (!query) return <>{text}</>;
  const lower = text.toLowerCase();
  const q = query.toLowerCase();
  const parts: React.ReactNode[] = [];
  let i = 0;
  // toLowerCase keeps the length for Cyrillic and Latin, so positions match the original.
  for (let at = lower.indexOf(q); at >= 0 && lower.length === text.length; at = lower.indexOf(q, at + q.length)) {
    parts.push(text.slice(i, at), <mark key={at}>{text.slice(at, at + q.length)}</mark>);
    i = at + q.length;
  }
  parts.push(text.slice(i));
  return <>{parts}</>;
}

export function ConversationView({
  read,
  turn,
  query,
  onClose,
}: {
  /** Must stay the same function while the conversation does. */
  read: () => Promise<Omit<Conversation, "file">>;
  turn: number;
  query: string;
  onClose: () => void;
}) {
  const t = useT();
  const { fail } = useApp();
  const [conv, setConv] = useState<Omit<Conversation, "file"> | null>(null);
  const target = useRef<HTMLElement>(null);
  useEffect(() => {
    let live = true;
    read()
      .then((c) => {
        if (live) setConv(c);
      })
      .catch(fail);
    return () => {
      live = false;
    };
  }, [read, fail]);
  useEffect(() => {
    target.current?.scrollIntoView({ block: "center" });
  }, [conv, turn]);

  return (
    <div className="flow-diff stack">
      <div className="row">
        <h2 className="grow" style={{ margin: 0, fontSize: "1.05em" }}>
          {t("search.conversation")}
          {conv && (
            <span className="muted small">
              {" "}
              · <bdi dir="ltr">{baseName(conv.project) || conv.project}</bdi> · {shortWhen(conv.started)}
            </span>
          )}
        </h2>
        <button className="icon-btn sm" title={t("common.close")} aria-label={t("common.close")} onClick={onClose}>
          <Icon name="x" size={16} />
        </button>
      </div>
      {!conv ? (
        <p className="muted">{t("common.loading")}</p>
      ) : (
        conv.turns.map((x, i) => (
          <section
            key={i}
            ref={i === turn ? target : undefined}
            className={`conv-turn${x.person ? " person" : ""}${i === turn ? " target" : ""}`}
          >
            <div className="row small muted" style={{ gap: 8 }}>
              <strong>{x.person ? t("search.you") : t("search.agent")}</strong>
              <span className="tabular">{shortWhen(x.at)}</span>
            </div>
            {x.text && (
              <div className="conv-text">
                <Highlight text={x.text} query={query} />
              </div>
            )}
            {x.actions.length > 0 && (
              <div className="conv-actions small muted">
                {x.actions.map((a, j) => (
                  <div key={j}>🔧 {a}</div>
                ))}
              </div>
            )}
          </section>
        ))
      )}
    </div>
  );
}
