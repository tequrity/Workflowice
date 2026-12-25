// Search in agent conversations: Ctrl+Shift+F in Flow. Searches Claude Code session files; a result opens the
// conversation in the centre at the matching message.
import { useEffect, useRef, useState } from "react";
import type { SearchHit } from "../api";
import { useT } from "../i18n";
import { baseName, markParts, shortWhen } from "../lib/flow";
import { useApp } from "../state/app";
import { Modal } from "./ui";

/** What a hit needs to be shown; how the conversation is named (`key`) differs between here and another computer. */
export type FoundHit = Omit<SearchHit, "file"> & { key: string };

export function ConversationSearch({
  search,
  title,
  hint,
  onOpen,
  onClose,
}: {
  /** Must stay the same function between renders. */
  search: (query: string) => Promise<FoundHit[]>;
  title: string;
  hint: string;
  onOpen: (hit: FoundHit, query: string) => void;
  onClose: () => void;
}) {
  const t = useT();
  const { fail } = useApp();
  const [q, setQ] = useState("");
  const [res, setRes] = useState<{ q: string; hits: FoundHit[] } | null>(null);
  const [sel, setSel] = useState(0);
  const list = useRef<HTMLUListElement>(null);
  useEffect(() => {
    const query = q.trim();
    if (query.length < 2) return;
    let live = true;
    const h = setTimeout(() => {
      search(query)
        .then((hits) => {
          if (live) {
            setRes({ q: query, hits });
            setSel(0);
          }
        })
        .catch(fail);
    }, 250);
    return () => {
      live = false;
      clearTimeout(h);
    };
  }, [q, search, fail]);
  const hits = res && q.trim().length >= 2 ? res.hits : [];
  const busy = q.trim().length >= 2 && res?.q !== q.trim();

  const onKey = (e: React.KeyboardEvent) => {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const n = Math.max(0, Math.min(hits.length - 1, sel + (e.key === "ArrowDown" ? 1 : -1)));
      setSel(n);
      list.current?.children[n]?.scrollIntoView({ block: "nearest" });
    } else if (e.key === "Enter" && hits[sel]) {
      e.preventDefault();
      onOpen(hits[sel], q.trim());
    }
  };

  return (
    <Modal title={title} onClose={onClose} wide>
      <div className="stack">
        <input
          className="input"
          value={q}
          placeholder={t("search.placeholder")}
          aria-label={t("search.placeholder")}
          onChange={(e) => setQ(e.target.value)}
          onKeyDown={onKey}
        />
        {q.trim().length < 2 ? (
          <p className="muted small" style={{ margin: 0 }}>
            {hint}
          </p>
        ) : busy && hits.length === 0 ? (
          <p className="muted small" style={{ margin: 0 }}>
            {t("search.busy")}
          </p>
        ) : hits.length === 0 ? (
          <p className="muted small" style={{ margin: 0 }}>
            {t("search.none")}
          </p>
        ) : (
          <ul ref={list} className="search-hits" role="listbox" aria-label={title}>
            {hits.map((h, i) => (
              <li
                key={`${h.key}:${h.turn}`}
                role="option"
                aria-selected={i === sel}
                className={i === sel ? "on" : ""}
                onMouseEnter={() => setSel(i)}
                onClick={() => onOpen(h, q.trim())}
              >
                <div className="row small muted" style={{ gap: 8 }}>
                  <span className="badge">{h.person ? t("search.you") : t("search.agent")}</span>
                  <bdi className="grow" dir="ltr">
                    {baseName(h.project) || h.project}
                  </bdi>
                  <span className="tabular">{shortWhen(h.at ?? h.started)}</span>
                </div>
                <Snippet hit={h} />
              </li>
            ))}
          </ul>
        )}
      </div>
    </Modal>
  );
}

function Snippet({ hit }: { hit: FoundHit }) {
  const [a, m, b] = markParts(hit.snippet, hit.mark);
  return (
    <div className="search-snippet">
      {a}
      <mark>{m}</mark>
      {b}
    </div>
  );
}
