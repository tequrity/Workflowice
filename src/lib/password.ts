// Validation of new password and login in forms, with the app's own explanations: the native WebKitGTK hints are
// English and often invisible.

/** Minimum for a new password, as in the core (`vault.rs`). Never for signing in: older profiles may have a shorter one. */
export const MIN_PASSWORD = 10;

/** What is wrong with the new password (translation key), or null. Characters are counted as in the core, not UTF-16 units. */
export function pwProblem(next: string, again: string): "onb.passwordShort" | "onb.mismatch" | null {
  if ([...next].length < MIN_PASSWORD) return "onb.passwordShort";
  if (next !== again) return "onb.mismatch";
  return null;
}

/** Login: lowercase Latin letters, digits, ".", "_", "-", 2 to 32 characters (as checked by the core, profiles.rs). */
export const LOGIN_RE = /^[a-z0-9._-]{2,32}$/;
