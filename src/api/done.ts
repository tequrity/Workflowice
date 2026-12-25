// "It is done": sent when the user finishes a task or an event, so that a style can celebrate it (ThemeFx, Demon Hunter).

const EVENT = "wf-triumph";

/** Pass a result through and announce it. */
export function announceDone<T>(result: T): T {
  if (typeof window !== "undefined") window.dispatchEvent(new CustomEvent(EVENT));
  return result;
}

/** Listen for finished work. Returns an unsubscribe function. */
export function onDone(run: () => void): () => void {
  window.addEventListener(EVENT, run);
  return () => window.removeEventListener(EVENT, run);
}
