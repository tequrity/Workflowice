// Top-level routing: first profile → sign-in → main window.
import { lazy, Suspense, useEffect, useState } from "react";
import { api } from "./api";
import { I18nProvider, useT } from "./i18n";
import { FlowNotifier } from "./components/FlowNotifier";
import { WorkGuard } from "./components/WorkGuard";
import { installCopyOnSelect, setCopyOnSelect } from "./lib/copyOnSelect";
import { Shell } from "./layout/Shell";
import { ThemeFx } from "./components/ThemeFx";
import { DataProblem } from "./screens/DataProblem";
import { Onboarding } from "./screens/Onboarding";
import { Unlock } from "./screens/Unlock";
import { AppProvider, useApp, type Page } from "./state/app";

/** Section code is split into lazy chunks. Each loads once: the same promise serves both rendering and
 *  preloading. */
const once = <T,>(f: () => Promise<T>) => {
  let p: Promise<T> | null = null;
  return () => (p ??= f());
};
const LOAD: Record<Page, () => Promise<{ default: () => React.JSX.Element }>> = {
  chat: once(() => import("./pages/Chat")),
  report: once(() => import("./pages/Report")),
  processes: once(() => import("./pages/Processes")),
  planner: once(() => import("./pages/Planner")),
  notes: once(() => import("./pages/Notes")),
  flow: once(() => import("./pages/Flow")),
  stats: once(() => import("./pages/Stats")),
  settings: once(() => import("./pages/Settings")),
};
const PAGES = Object.fromEntries(Object.entries(LOAD).map(([k, f]) => [k, lazy(f)])) as Record<
  Page,
  React.LazyExoticComponent<() => React.JSX.Element>
>;

/** Remaining sections' code loads at idle moments after sign-in, one at a time, so the first visit to a section does not wait for
 *  downloading and parsing its code. */
export function usePrefetchPages(on: boolean, load: Record<string, () => Promise<unknown>> = LOAD) {
  useEffect(() => {
    if (!on) return;
    const ric = (window as { requestIdleCallback?: (f: () => void, o?: { timeout: number }) => number })
      .requestIdleCallback;
    const later = (f: () => void) => (ric ? ric(f, { timeout: 3000 }) : window.setTimeout(f, 200));
    const queue = Object.values(load);
    let stop = false;
    const next = () => {
      if (stop) return;
      const f = queue.shift();
      if (f)
        void f()
          .catch(() => {})
          .then(() => later(next));
    };
    const id = window.setTimeout(() => later(next), 1500);
    return () => {
      stop = true;
      clearTimeout(id);
    };
  }, [on, load]);
}

function Toasts() {
  const { toasts, dismissToast } = useApp();
  return (
    <div className="toasts" role="status" aria-live="polite">
      {toasts.map((x) => (
        <div key={x.id} className={`toast ${x.kind === "error" ? "error" : ""}`}>
          {/* The news text is written in ink (Grimoire); in other styles the wrapper changes nothing. */}
          <span className="ink-wrap">
            <span className="ink-in">{x.text}</span>
          </span>
          {x.action && (
            <button
              className="toast-action"
              onClick={() => {
                dismissToast(x.id);
                x.action?.run();
              }}
            >
              {x.action.label}
            </button>
          )}
        </div>
      ))}
    </div>
  );
}

/** Copy on select across the whole app while enabled in settings. */
function CopyOnSelect() {
  const { settings } = useApp();
  const on = settings.copyOnSelect !== false;
  useEffect(() => {
    setCopyOnSelect(on);
  }, [on]);
  useEffect(() => installCopyOnSelect(document), []);
  return null;
}

function Root() {
  const t = useT();
  const { info, profiles, me, page, restored, fail, lock } = useApp();
  const [adding, setAdding] = useState(false);
  const [switchTo, setSwitchTo] = useState<string | null>(null);
  usePrefetchPages(!!me);

  if (!info)
    return (
      <div className="auth">
        <p className="muted">{t("common.loading")}</p>
      </div>
    );
  if (profiles.problem) return <DataProblem problem={profiles.problem} />;
  if (adding || profiles.profiles.length === 0) {
    return <Onboarding onCancel={profiles.profiles.length ? () => setAdding(false) : undefined} />;
  }
  if (!me)
    return (
      <Unlock
        key={switchTo ?? "last"}
        initialId={switchTo ?? profiles.lastProfile}
        onNewProfile={() => setAdding(true)}
      />
    );

  const Current = PAGES[page];
  return (
    <>
      <ThemeFx />
      <Shell
        onSwitch={(id) => {
          setSwitchTo(id);
          lock().catch(fail);
        }}
        onAdd={() => {
          lock()
            .then(() => setAdding(true))
            .catch(fail);
        }}
      >
        <Suspense
          fallback={
            <p className="muted" style={{ padding: 22 }}>
              {t("common.loading")}
            </p>
          }
        >
          <Current key={restored} />
        </Suspense>
        <FlowNotifier />
        <WorkGuard />
        <CopyOnSelect />
      </Shell>
    </>
  );
}

function WithLang() {
  const { lang } = useApp();
  return (
    <I18nProvider lang={lang}>
      <Root />
      <Toasts />
    </I18nProvider>
  );
}

/** What to do with a link click in chat, reports, notes: external goes to the browser; attachments (`wffile://…`, or on
 *  Windows and Android `http://wffile.localhost/…`) open as a file; `#…` is left alone (in-page navigation);
 *  everything else (relative URLs) goes nowhere, otherwise the app window would navigate to a foreign page with no way back. */
export type LinkAction =
  { kind: "external"; href: string } | { kind: "file"; id: string } | { kind: "keep" } | { kind: "block" };

export function linkAction(href: string): LinkAction {
  if (!href || href.startsWith("#")) return { kind: "keep" };
  let url: URL;
  try {
    url = new URL(href, window.location.href);
  } catch {
    return { kind: "block" };
  }
  if (url.protocol === "wffile:" || url.hostname === "wffile.localhost") {
    const id = decodeURIComponent(url.pathname.replace(/^\/+/, ""));
    return id ? { kind: "file", id } : { kind: "block" };
  }
  if (url.protocol === "mailto:" || (/^https?:$/.test(url.protocol) && url.origin !== window.location.origin)) {
    return { kind: "external", href };
  }
  return { kind: "block" };
}

/** External URL of the link under `target` (or null). */
export function externalHref(target: EventTarget | null): string | null {
  const a = target instanceof Element ? target.closest("a[href]") : null;
  const l = linkAction(a?.getAttribute("href") ?? "");
  return l.kind === "external" ? l.href : null;
}

export function App() {
  useEffect(() => {
    const onClick = (e: MouseEvent) => {
      // Already handled (the help panel opens its own links), otherwise it would open twice.
      if (e.defaultPrevented) return;
      const a = e.target instanceof Element ? e.target.closest("a[href]") : null;
      if (!a) return;
      const l = linkAction(a.getAttribute("href") ?? "");
      if (l.kind === "keep") return;
      e.preventDefault();
      if (l.kind === "external") api.openUrl(l.href).catch(() => {});
      else if (l.kind === "file") api.openAttachment(l.id).catch(() => {});
    };
    document.addEventListener("click", onClick);
    return () => document.removeEventListener("click", onClick);
  }, []);
  return (
    <AppProvider>
      <WithLang />
    </AppProvider>
  );
}
