// Screens that others must not see (Flow of another computer on the phone): no screenshots, no recordings, nothing in
// the list of recent apps (SecureScreen.kt), and an empty page while the app is in the background. Dialogs included:
// they lie outside of the screen that opened them.
import { useLayoutEffect, useState } from "react";

declare global {
  interface Window {
    /** Android only. Returns when the window is protected; `false`: it isn't. */
    WfSecure?: { set(on: boolean): boolean };
  }
}

/** On <html> while the app is away; hides the whole page (styles in pair.css). */
export const AWAY = "wf-away";
/** The last private frame must be off the screen before the window opens up again. */
const LEAVE_MS = 400;
const RETRY_MS = 500;

let holders = 0;
let leaving: ReturnType<typeof setTimeout> | undefined;

const follow = () => document.documentElement.classList.toggle(AWAY, document.visibilityState === "hidden");

/** Protect the window; `false`: Android didn't, so nothing private may be drawn. */
function hold(): boolean {
  clearTimeout(leaving);
  if (holders++ === 0) {
    document.addEventListener("visibilitychange", follow);
    follow();
  }
  return window.WfSecure?.set(true) ?? true;
}

function release() {
  if (--holders > 0) return;
  leaving = setTimeout(() => {
    document.removeEventListener("visibilitychange", follow);
    document.documentElement.classList.remove(AWAY);
    window.WfSecure?.set(false);
  }, LEAVE_MS);
}

/** `true` once the window is protected: draw private content only then. It stays protected while this is mounted. */
export function useSecureScreen(): boolean {
  const [ready, setReady] = useState(false);
  useLayoutEffect(() => {
    let retry: ReturnType<typeof setInterval> | undefined;
    // eslint-disable-next-line react-hooks/set-state-in-effect -- before the browser paints, so no frame is empty
    if (hold()) setReady(true);
    else {
      retry = setInterval(() => {
        if (!window.WfSecure!.set(true)) return;
        clearInterval(retry);
        setReady(true);
      }, RETRY_MS);
    }
    return () => {
      clearInterval(retry);
      release();
    };
  }, []);
  return ready;
}
