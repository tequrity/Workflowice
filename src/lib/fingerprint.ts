// Fingerprint unlock on the phone. Optional: the password always remains available.
//
// The profile password is encrypted with an Android Keystore key that only works after a fingerprint (official
// Tauri plugin, AES-GCM; the key never leaves the phone's secure storage and is invalidated when a new fingerprint
// is enrolled). Only the ciphertext is kept in page storage; without the owner's finger it is useless.
// It goes neither to sync nor to Android backups (allowBackup=false).
import { biometricCipher, checkStatus } from "@tauri-apps/plugin-biometric";
import { isAndroid } from "./platform";

const SEALED = (id: string) => `wf.fp.${id}`;
const DECLINED = (id: string) => `wf.fp.no.${id}`;

/** The fingerprint no longer works (a new fingerprint was added, screen lock removed); the password is required. */
export class FingerprintReset extends Error {}

export type Cipher = (reason: string, data: { dataToEncrypt?: string; dataToDecrypt?: string }) => Promise<string>;

const nativeCipher: Cipher = async (reason, data) =>
  (await biometricCipher(reason, { ...data, allowDeviceCredential: false, confirmationRequired: false })).data;

function text(e: unknown): string {
  if (typeof e === "string") return e;
  if (e && typeof e === "object" && "message" in e) return String((e as { message: unknown }).message);
  return String(e);
}

/** The user dismissed the fingerprint prompt; not an error. */
function cancelled(e: unknown): boolean {
  return /cancel/i.test(text(e)) || /userCancel|systemCancel|appCancel/.test(JSON.stringify(e ?? ""));
}

/** The key was invalidated or the ciphertext is corrupted; the saved password can no longer be decrypted. */
function broken(e: unknown): boolean {
  return /cipher|decrypt|invalidated|key/i.test(text(e));
}

export function fingerprintOn(id: string): boolean {
  return !!localStorage.getItem(SEALED(id));
}

export function forgetFingerprint(id: string): void {
  localStorage.removeItem(SEALED(id));
}

/** Whether this phone has fingerprints enrolled for unlocking (never on desktop). */
export async function fingerprintAvailable(android = isAndroid()): Promise<boolean> {
  if (!android) return false;
  try {
    return (await checkStatus()).isAvailable;
  } catch {
    return false;
  }
}

/** Offer fingerprint unlock after a password login: fingerprints exist, it is not enabled yet and the user has not declined. */
export async function shouldOfferFingerprint(id: string, available = fingerprintAvailable): Promise<boolean> {
  return !fingerprintOn(id) && !localStorage.getItem(DECLINED(id)) && (await available());
}

export function declineFingerprint(id: string): void {
  localStorage.setItem(DECLINED(id), "1");
}

/** Enable: encrypt the password with a key that works only with a fingerprint. `false` if the user cancelled. */
export async function enableFingerprint(
  id: string,
  password: string,
  reason: string,
  cipher: Cipher = nativeCipher,
): Promise<boolean> {
  try {
    localStorage.setItem(SEALED(id), await cipher(reason, { dataToEncrypt: password }));
    localStorage.removeItem(DECLINED(id));
    return true;
  } catch (e) {
    if (cancelled(e)) return false;
    throw e;
  }
}

/** Password via fingerprint. `null` if the user cancelled; `FingerprintReset` if the fingerprint was invalidated and the password is required. */
export async function passwordByFingerprint(
  id: string,
  reason: string,
  cipher: Cipher = nativeCipher,
): Promise<string | null> {
  const sealed = localStorage.getItem(SEALED(id));
  if (!sealed) return null;
  try {
    return await cipher(reason, { dataToDecrypt: sealed });
  } catch (e) {
    if (cancelled(e)) return null;
    if (broken(e)) {
      forgetFingerprint(id);
      throw new FingerprintReset();
    }
    throw e;
  }
}
