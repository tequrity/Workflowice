// Where the app runs. The phone layout is triggered by window width, not by device: a narrow desktop window
// looks the same, and tests see it in a regular browser. The device matters only for hiding what does not exist
// on a phone at all: Flow and agents, data folder choice, autostart and tray.
import { useSyncExternalStore } from "react";

// Defined in `api/`, which needs it and must not depend on `lib/`.
export { isAndroid } from "../api/platform";

/** Width at which the phone layout kicks in (the same breakpoint is in `mobile.css`). */
export const PHONE_QUERY = "(max-width: 640px)";

function subscribe(cb: () => void): () => void {
  const m = window.matchMedia?.(PHONE_QUERY);
  if (!m) return () => {};
  m.addEventListener("change", cb);
  return () => m.removeEventListener("change", cb);
}

/** Whether the window is currently narrow (phone layout); updates on resize or rotation. */
export function useNarrow(): boolean {
  return useSyncExternalStore(
    subscribe,
    () => window.matchMedia?.(PHONE_QUERY).matches ?? false,
    () => false,
  );
}
