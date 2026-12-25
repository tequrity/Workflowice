// Scanning the desktop's QR code on the phone. The camera screen is native (ScanActivity.kt): it asks for the camera
// permission itself, only while scanning. Without a camera or the permission, the string can still be pasted by hand.
// The code's text is untrusted: linkKind() decides what to do with it, and the core validates the string.
import type { useT } from "../i18n";

/** Mirrors ScanResult.kt. */
export type ScanResult = { outcome: "scanned"; text: string } | { outcome: "cancelled" | "denied" | "unavailable" };

declare global {
  interface Window {
    /** Android only: opens the camera screen (QrScan.kt). */
    WfScan: { start(hint: string, cancel: string, dark: boolean): void };
    /** Receives the answer of the camera screen that is open now. */
    __wfScan?: (result: ScanResult) => void;
  }
}

/** What the camera screen says, and why there is no camera. */
export type ScanTexts = { hint: string; denied: string; unavailable: string };

/**
 * Scans a QR code; `null` means the user closed the camera without scanning. Throws a translated error if there is no
 * camera access.
 */
export async function scanQr(
  t: ReturnType<typeof useT>,
  dark: boolean,
  texts: ScanTexts = {
    hint: t("sync.scanHint"),
    denied: t("sync.scanDenied"),
    unavailable: t("sync.scanNoCamera"),
  },
): Promise<string | null> {
  // A second tap before the camera screen covers the button must not open a second one.
  if (window.__wfScan) return null;
  const result = await new Promise<ScanResult>((resolve) => {
    window.__wfScan = resolve;
    window.WfScan.start(texts.hint, t("common.cancel"), dark);
  }).finally(() => {
    delete window.__wfScan;
  });
  switch (result.outcome) {
    case "scanned":
      return result.text;
    case "cancelled":
      return null;
    case "denied":
      throw new Error(texts.denied);
    case "unavailable":
      throw new Error(texts.unavailable);
  }
}
