// "?" / F1 help in a side panel: the guide for the current page.
import { useEffect, useMemo, useRef, useState, type MouseEvent } from "react";
import { api } from "../api";
import { useLang, useT } from "../i18n";
import { renderMarkdown } from "../lib/markdown";
import type { Page } from "../state/app";
import { Icon } from "./Icon";

const GUIDES = import.meta.glob("../../docs/guides/**/*.md", {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;

export const PAGE_GUIDE: Record<Page, string> = {
  chat: "Chat",
  report: "Report",
  processes: "Processes",
  planner: "Planner",
  notes: "Notes",
  flow: "Flow",
  stats: "Stats",
  settings: "Settings",
};

/** Guide by file name without .md (Chat, sync-server, phone…): in the app language (`docs/guides/<lang>/`); if it
 * is missing, in English, then Ukrainian. Ukrainian guides live directly in `docs/guides/`. */
export function guideNamed(name: string, lang: string): string | null {
  const uk = GUIDES[`../../docs/guides/${name}.md`];
  if (lang === "uk") return uk ?? null;
  return GUIDES[`../../docs/guides/${lang}/${name}.md`] ?? GUIDES[`../../docs/guides/en/${name}.md`] ?? uk ?? null;
}

/** Heading anchor as on GitHub: "## Як почати роботу" → як-почати-роботу. Combining marks (\p{M}: vowel signs
 * in Devanagari and Bengali, Japanese dakuten) are kept, as on GitHub. */
export function slug(text: string): string {
  return text
    .trim()
    .toLowerCase()
    .replace(/[^\p{L}\p{M}\p{N}\s_-]/gu, "")
    .replace(/\s/g, "-");
}

/** Where a guide link points: another guide (with an anchor), an anchor in this one, an external URL, or nowhere. */
export function helpLink(href: string): { guide?: string; anchor?: string; url?: string } {
  if (/^https?:\/\//i.test(href)) return { url: href };
  const [path, hash] = href.split("#");
  const anchor = hash ? decodeURIComponent(hash) : undefined;
  if (!path) return { anchor };
  const m = /([^/]+)\.md$/i.exec(decodeURIComponent(path));
  return m ? { guide: m[1], anchor } : {};
}

export function HelpPanel({ page, onClose }: { page: Page; onClose: () => void }) {
  const t = useT();
  const lang = useLang();
  // Links in a guide open the other guide right here in the panel; following them normally would reload the whole app
  // and lose the tab and drafts.
  const [guide, setGuide] = useState(PAGE_GUIDE[page]);
  const [anchor, setAnchor] = useState<string | undefined>();
  // Another page means its guide (state reset during render, avoiding an extra effect round-trip).
  const [forPage, setForPage] = useState(page);
  if (forPage !== page) {
    setForPage(page);
    setGuide(PAGE_GUIDE[page]);
    setAnchor(undefined);
  }
  const body = useRef<HTMLDivElement>(null);
  const panel = useRef<HTMLElement>(null);
  const html = useMemo(() => {
    const md = guideNamed(guide, lang);
    // Guide screenshots live alongside in docs/guides/img; the app shows only the text.
    return md ? renderMarkdown(md.replace(/!\[[^\]]*\]\([^)]*\)\n?/g, "")) : null;
  }, [guide, lang]);
  useEffect(() => {
    const root = body.current;
    if (!root) return;
    const h = anchor
      ? [...root.querySelectorAll("h1,h2,h3,h4")].find((x) => slug(x.textContent ?? "") === slug(anchor))
      : null;
    if (h) h.scrollIntoView({ block: "start" });
    else root.scrollTop = 0;
  }, [html, anchor]);
  // When opened, focus moves into the panel so keys do not reach the page below; Esc closes it.
  // When closed, focus returns where it was (the "?" button or a page field), not to the document start.
  useEffect(() => {
    const prev = document.activeElement as HTMLElement | null;
    panel.current?.focus();
    return () => {
      if (prev?.isConnected) prev.focus();
    };
  }, []);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (document.querySelector(".backdrop")) return; // a dialog on top owns Esc
      const inPanel = e.target instanceof Node && !!panel.current?.contains(e.target);
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopImmediatePropagation();
        onClose();
        return;
      }
      const editing =
        e.target instanceof HTMLElement &&
        (e.target.isContentEditable || !!e.target.closest("input, textarea, select, .xterm"));
      // Page hotkeys are disabled while the help is being read; typing into a field the user clicked into still works.
      if (!inPanel && !editing && e.key !== "F1" && e.key !== "Tab") e.stopImmediatePropagation();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [onClose]);
  const onClick = (e: MouseEvent<HTMLDivElement>) => {
    const a = (e.target as Element).closest("a");
    const href = a?.getAttribute("href");
    if (!href) return;
    e.preventDefault();
    const l = helpLink(href);
    if (l.url) void api.openUrl(l.url).catch(() => {});
    else if (l.guide && guideNamed(l.guide, lang)) {
      setGuide(l.guide);
      setAnchor(l.anchor);
    } else if (l.anchor) {
      setAnchor(undefined);
      requestAnimationFrame(() => setAnchor(l.anchor));
    }
  };
  return (
    <aside className="help-panel" aria-label={t("help.title")} ref={panel} tabIndex={-1}>
      <div className="topbar">
        {guide !== PAGE_GUIDE[page] && (
          <button
            className="icon-btn"
            data-back
            onClick={() => {
              setGuide(PAGE_GUIDE[page]);
              setAnchor(undefined);
            }}
            aria-label={t("common.back")}
            title={t("common.back")}
          >
            <Icon name="chevronLeft" />
          </button>
        )}
        <h1 className="grow">{t("help.title")}</h1>
        <button className="icon-btn" data-close onClick={onClose} aria-label={t("common.close")}>
          <Icon name="x" />
        </button>
      </div>
      <div className="help-body" ref={body} onClick={onClick}>
        {html ? (
          <div className="md" dangerouslySetInnerHTML={{ __html: html }} />
        ) : (
          <p className="muted">{t("help.missing")}</p>
        )}
        <p className="muted small">{t("help.hint")}</p>
      </div>
    </aside>
  );
}
