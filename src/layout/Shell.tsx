// Window shell, shared by all styles: separate cards with gaps for the section rail (icons only or with labels, toggle
// at the bottom), the page's top card, the page itself and the right column (calendar and events; in Flow, stats and
// projects).
import { AccessChips } from "../components/AccessChips";
import { UpdateWatcher } from "../components/AppUpdate";
import { LocalNetworkGate } from "../components/LocalNetwork";
import { AppLogo } from "../components/AppLogo";
import { ErrorBoundary } from "../components/ErrorBoundary";
import { startTransition, useEffect, useRef, useState, type ReactNode } from "react";
import { Calendar } from "../components/Calendar";
import { DayPanel } from "../components/DayPanel";
import { HelpPanel } from "../components/HelpPanel";
import { Icon, type IconName } from "../components/Icon";
import { ProfileMenu } from "../components/Profiles";
import { useT, type Key } from "../i18n";
import { useFlowBadge } from "../lib/flowBadge";
import { useRemoteWaiting } from "../lib/remoteStore";
import { Modal } from "../components/ui";
import { useApp, type Page } from "../state/app";
import { applyAppearance, resolveMode } from "../theme/tokens";
import { isAndroid } from "../lib/platform";
import { useSystemBack } from "../lib/back";

const NAV: { page: Page; icon: IconName; label: Key }[] = [
  { page: "chat", icon: "chat", label: "nav.chat" },
  { page: "report", icon: "report", label: "nav.report" },
  { page: "processes", icon: "processes", label: "nav.processes" },
  { page: "planner", icon: "calendar", label: "nav.planner" },
  { page: "notes", icon: "notes", label: "nav.notes" },
  { page: "flow", icon: "terminal", label: "nav.flow" },
  { page: "stats", icon: "stats", label: "nav.stats" },
  { page: "settings", icon: "settings", label: "nav.settings" },
];

/** On a phone eight sections would be too narrow for a finger: the two least used ones are behind "More". */
const BEHIND_MORE: Page[] = ["stats", "settings"];

export function navFor(android: boolean) {
  return android
    ? { shown: NAV.filter((n) => !BEHIND_MORE.includes(n.page)), more: NAV.filter((n) => BEHIND_MORE.includes(n.page)) }
    : { shown: NAV, more: [] };
}

export function useReportTabName(): string {
  const t = useT();
  const { settings } = useApp();
  const custom = typeof settings.reportTabName === "string" ? settings.reportTabName.trim() : "";
  return custom || t("nav.report");
}

/** Agents waiting for the user (yellow count) and a channel failure (red dot), visible from any page. */
function FlowBadge() {
  const t = useT();
  const local = useFlowBadge();
  const remote = useRemoteWaiting();
  const b = { waiting: local.waiting + remote, failed: local.failed };
  if (!b.waiting && !b.failed) return null;
  return (
    <span className="nav-badges">
      {b.waiting > 0 && (
        <span
          className="nav-badge waiting"
          title={t("flow.badgeWaiting", { n: b.waiting })}
          aria-label={t("flow.badgeWaiting", { n: b.waiting })}
        >
          {b.waiting}
        </span>
      )}
      {b.failed && (
        <span className="nav-badge failed" title={t("flow.badgeFailed")} aria-label={t("flow.badgeFailed")} />
      )}
    </span>
  );
}

export function Shell({
  children,
  onSwitch,
  onAdd,
}: {
  children: ReactNode;
  onSwitch: (id: string) => void;
  onAdd: () => void;
}) {
  const t = useT();
  const { page, setPage, pageBack, helpOpen, setHelpOpen, settings, setSetting, fail } = useApp();
  // Android system Back: only while the app's main window is open; nothing changes on desktop.
  useSystemBack(isAndroid(), pageBack);
  const reportName = useReportTabName();
  // Section rail: icons only by default (more room for work), labels behind a toggle. Stored per profile.
  // A slid-out column belongs to the page it was opened on: navigating to another page hides it.
  const [rightOpenOn, setRightOpenOn] = useState<Page | null>(null);
  const rightOpen = rightOpenOn === page;
  const setRightOpen = (f: (v: boolean) => boolean) => setRightOpenOn(f(rightOpen) ? page : null);
  const right = useRef<HTMLElement>(null);
  // The slid-out column hides on Esc, on an outside click and on navigating to another page.
  useEffect(() => {
    if (!rightOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !document.querySelector(".backdrop")) setRightOpenOn(null);
    };
    const onDown = (e: PointerEvent) => {
      const el = e.target as Element;
      if (!right.current?.contains(el) && !el.closest(".right-toggle, .backdrop, .popover")) setRightOpenOn(null);
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("pointerdown", onDown);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("pointerdown", onDown);
    };
  }, [rightOpen]);
  const wide = settings.navWide === true;
  const nav = navFor(isAndroid());
  const [more, setMore] = useState(false);
  return (
    <div className={`shell${wide ? " nav-wide" : ""}${rightOpen ? " right-open" : ""}`} data-page={page}>
      <nav className="side" aria-label="Workflowice">
        <div className="brand" title="Workflowice">
          <AppLogo />
          <span>Workflowice</span>
        </div>
        {nav.shown.map((n) => {
          const label = n.page === "report" ? reportName : t(n.label);
          return (
            <button
              key={n.page}
              className="nav-item"
              aria-current={page === n.page ? "page" : undefined}
              onClick={() => setPage(n.page)}
              title={label}
              aria-label={label}
            >
              <Icon name={n.icon} />
              <span>{label}</span>
              {n.page === "flow" && <FlowBadge />}
            </button>
          );
        })}
        {nav.more.length > 0 && (
          <button
            className="nav-item"
            aria-current={nav.more.some((n) => n.page === page) ? "page" : undefined}
            aria-haspopup="dialog"
            aria-label={t("nav.more")}
            onClick={() => setMore(true)}
          >
            <Icon name="more" />
          </button>
        )}
        <ProfileMenu onSwitch={onSwitch} onAdd={onAdd} />
        <button
          className="nav-item nav-toggle"
          onClick={() => setSetting("navWide", !wide).catch(fail)}
          aria-expanded={wide}
          title={t(wide ? "nav.collapse" : "nav.expand")}
          aria-label={t(wide ? "nav.collapse" : "nav.expand")}
        >
          <Icon name={wide ? "chevronLeft" : "chevronRight"} />
          <span>{t("nav.collapse")}</span>
        </button>
      </nav>
      {more && (
        <Modal sheet title={t("nav.more")} onClose={() => setMore(false)}>
          <div>
            {nav.more.map((n) => (
              <button
                key={n.page}
                className="mi"
                aria-current={page === n.page ? "page" : undefined}
                onClick={() => {
                  setMore(false);
                  setPage(n.page);
                }}
              >
                <Icon name={n.icon} size={20} />
                <span className="t">
                  <b>{t(n.label)}</b>
                </span>
              </button>
            ))}
          </div>
        </Modal>
      )}
      <main className="main">
        {/* A crashed page shows an explanation in its place while the rail keeps working; another page resets the error. */}
        <ErrorBoundary
          scope="page"
          resetKey={page}
          head={
            <TopBar title={page === "report" ? reportName : t(NAV.find((n) => n.page === page)?.label ?? "nav.chat")} />
          }
        >
          {children}
        </ErrorBoundary>
        {helpOpen && <HelpPanel page={page} onClose={() => setHelpOpen(false)} />}
        <UpdateWatcher />
        <LocalNetworkGate />
      </main>
      {/* In Flow the right side holds stats and the projects folder (the page renders them here, see pages/Flow.tsx). */}
      {/* Narrow desktop window: the right column slides out, otherwise it would squeeze the chat feed and input to a
          few pixels. The button is visible only when the column is hidden (styles.css). */}
      <button
        className="right-toggle"
        onClick={() => setRightOpen((v) => !v)}
        aria-expanded={rightOpen}
        aria-label={t(page === "flow" ? "shell.rightFlow" : "shell.rightDay")}
        title={t(page === "flow" ? "shell.rightFlow" : "shell.rightDay")}
      >
        <Icon name={rightOpen ? "chevronRight" : "chevronLeft"} size={18} />
      </button>
      <aside className="right" id={page === "flow" ? "flow-right" : undefined} ref={right}>
        {page !== "flow" && (
          <>
            <Calendar />
            <DayPanel />
          </>
        )}
      </aside>
    </div>
  );
}

/**
 * Light/dark theme toggle in the top card. It replaces "Follow system" with the opposite of what is currently on
 * screen.
 */
function ModeToggle() {
  const t = useT();
  const { appearance, setSetting, fail } = useApp();
  const systemDark = window.matchMedia?.("(prefers-color-scheme: dark)").matches ?? false;
  const dark = resolveMode(appearance.theme, systemDark) === "dark";
  const label = t(dark ? "theme.toLight" : "theme.toDark");
  // Apply the new theme to the page first (CSS variables), then the React re-render in a transition after the new-theme frame.
  const toggle = () => {
    const next = { ...appearance, theme: dark ? ("light" as const) : ("dark" as const) };
    applyAppearance(next, systemDark);
    startTransition(() => {
      setSetting("appearance", next).catch(fail);
    });
  };
  return (
    <button className="btn sm mode-toggle" onClick={toggle} title={label} aria-label={label}>
      <Icon name={dark ? "moon" : "sun"} size={16} />
      <span>{t(dark ? "set.theme.dark" : "set.theme.light")}</span>
    </button>
  );
}

/** The page's top card: title (and subtitle), page actions, theme toggle and the "?" help in the top-right corner. */
export function TopBar({ title, sub, children }: { title: ReactNode; sub?: ReactNode; children?: ReactNode }) {
  const t = useT();
  const { setHelpOpen } = useApp();
  return (
    <header className="topbar">
      {/* Themed-style ornament behind the title (Ice Citadel: aurora, rays, lancet window); hidden in other styles.
          Decoration only: no clicks and no text for screen readers. */}
      <span className="topbar-fx" aria-hidden="true">
        <i className="a1" />
        <i className="a2" />
        <i className="a3" />
        <b />
        <i className="emb" />
        <i className="g" />
      </span>
      <div className="topbar-title grow">
        <h1>{title}</h1>
        {sub && <span className="topbar-sub">{sub}</span>}
      </div>
      {children && <div className="topbar-actions">{children}</div>}
      <AccessChips />
      <ModeToggle />
      <button
        className="icon-btn topbar-help"
        onClick={() => setHelpOpen((v) => !v)}
        aria-label={t("common.help")}
        title={`${t("common.help")} (F1)`}
      >
        <Icon name="help" />
      </button>
    </header>
  );
}
