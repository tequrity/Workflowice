// UI error boundary: if rendering crashes, the user sees an explanation and buttons instead of a bare background. The
// page-level one lives in the shell (the section bar stays, navigating to another page clears the error), the root one
// in main.tsx. The error message is neither shown nor logged: it may contain user data (task title, path, note).
import { isTauri } from "@tauri-apps/api/core";
import { Component, type ErrorInfo, type ReactNode } from "react";
import { api } from "../api";
import { asLang, I18nProvider, useT, type Lang } from "../i18n";
import { applyAppearance, normalizeAppearance } from "../theme/tokens";

export type ErrorDetails = { name: string; stack: string };

/** Only safe parts: the error name (letters and digits) and the React component stack (component and bundle file names). */
export function safeDetails(error: unknown, componentStack: string | null | undefined): ErrorDetails {
  const raw =
    typeof error === "object" && error !== null && typeof (error as { name?: unknown }).name === "string"
      ? (error as { name: string }).name
      : "";
  const name = raw.replace(/[^A-Za-z0-9_]/g, "").slice(0, 80) || "Error";
  return { name, stack: (componentStack ?? "").trim().slice(0, 4000) };
}

type Scope = "page" | "root";
type Props = {
  scope: Scope;
  /** Changing the key (another page) clears the error. */ resetKey?: unknown;
  children: ReactNode;
  /** The page's top card (title and "?") that the shell draws above the explanation, so that help stays available. */
  head?: ReactNode;
};
type State = { details: ErrorDetails | null };

export class ErrorBoundary extends Component<Props, State> {
  state: State = { details: null };

  static getDerivedStateFromError(error: unknown): State {
    return { details: safeDetails(error, "") };
  }

  componentDidCatch(error: unknown, info: ErrorInfo) {
    const details = safeDetails(error, info.componentStack);
    this.setState({ details });
    // The app crashed before applying the theme (first render): use at least the system theme rather than always light.
    if (this.props.scope === "root" && !document.documentElement.dataset.mode) {
      applyAppearance(normalizeAppearance({}), window.matchMedia?.("(prefers-color-scheme: dark)").matches ?? false);
    }
    // App log (desktop and phone); nothing in a browser without the core.
    if (isTauri()) api.uiError(details.name, details.stack).catch(() => {});
  }

  componentDidUpdate(prev: Props) {
    if (this.state.details && !Object.is(prev.resetKey, this.props.resetKey)) this.setState({ details: null });
  }

  reset = () => this.setState({ details: null });

  render() {
    const { details } = this.state;
    if (!details) return this.props.children;
    const fallback = (
      <Fallback scope={this.props.scope} details={details} onRetry={this.reset} head={this.props.head} />
    );
    // The root boundary sits above the app's translation providers, so it takes the language from the document (the app writes it there).
    if (this.props.scope === "root") {
      const lang: Lang = asLang(document.documentElement.lang);
      return <I18nProvider lang={lang}>{fallback}</I18nProvider>;
    }
    return fallback;
  }
}

function Fallback({
  scope,
  details,
  onRetry,
  head,
}: {
  scope: Scope;
  details: ErrorDetails;
  onRetry: () => void;
  head?: ReactNode;
}) {
  const t = useT();
  const card = (
    <div className="auth-card raised error-fallback" role="alert">
      <h2>{t("err.title")}</h2>
      <p>{t(scope === "root" ? "err.rootText" : "err.pageText")}</p>
      <div className="row error-fallback-actions">
        <button className="btn primary" onClick={onRetry}>
          {t("err.retry")}
        </button>
        <button className="btn" onClick={() => window.location.reload()}>
          {t("err.reload")}
        </button>
      </div>
      <details className="error-fallback-details">
        <summary>{t("err.details")}</summary>
        <p className="small muted">{t("err.detailsHint")}</p>
        <pre className="inset small">
          {details.name}
          {details.stack ? `\n${details.stack}` : ""}
        </pre>
      </details>
    </div>
  );
  if (scope === "root") return <div className="auth">{card}</div>;
  return (
    <>
      {head}
      <div className="page error-page">{card}</div>
    </>
  );
}
