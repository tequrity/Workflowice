import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { ReminderWindow } from "./reminder/ReminderWindow";
import "./styles.css";
import "./access.css";
import "./pair.css";
import "./theme/fx.css";
import "./theme/cyber.css";
import "./theme/diesel.css";
import "./theme/matrix.css";
import "./theme/glass.css";
import "./theme/cathedral.css";
import "./theme/heraldic.css";
import "./theme/grimoire.css";
import "./theme/citadel.css";
import "./theme/winter.css";
import "./theme/hunter.css";
// The phone layout goes last so it overrides theme rules.
import "./mobile.css";
import "./remote.css";
import "./theme/fonts";

const reminder = /^#\/reminder\/([\w-]+)$/.exec(window.location.hash);

// The app window doesn't scroll; pages inside it do. If focus or the browser's built-in find still shifts the document,
// put it back, otherwise a phone shows nothing but the background.
window.addEventListener(
  "scroll",
  () => {
    if (window.scrollX || window.scrollY) window.scrollTo(0, 0);
  },
  { passive: true },
);

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    {/* Last line of defence: even if the whole shell crashes, the user sees an explanation rather than just the
        background. */}
    <ErrorBoundary scope="root">{reminder ? <ReminderWindow label={reminder[1]} /> : <App />}</ErrorBoundary>
  </StrictMode>,
);
