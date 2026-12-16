import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Cipher } from "./fingerprint";

const status = vi.fn(async () => ({ isAvailable: true, biometryType: 1 }));
vi.mock("@tauri-apps/plugin-biometric", () => ({ checkStatus: () => status(), biometricCipher: vi.fn() }));
const fp = await import("./fingerprint");

// The Keystore key here is a simple "wrapper" to test the logic without a phone.
const sealer =
  (reject?: unknown): Cipher =>
  async (_reason, d) => {
    if (reject) throw reject;
    return d.dataToEncrypt !== undefined
      ? `sealed:${d.dataToEncrypt}`
      : String(d.dataToDecrypt).replace(/^sealed:/, "");
  };

beforeEach(() => {
  localStorage.clear();
  status.mockResolvedValue({ isAvailable: true, biometryType: 1 });
});

describe("fingerprint sign-in", () => {
  it("enabling stores only ciphertext, and the fingerprint returns the same password", async () => {
    expect(await fp.enableFingerprint("p1", "secret-pass-1", "r", sealer())).toBe(true);
    expect(fp.fingerprintOn("p1")).toBe(true);
    expect(JSON.stringify({ ...localStorage })).not.toMatch(/"secret-pass-1"/);
    expect(await fp.passwordByFingerprint("p1", "r", sealer())).toBe("secret-pass-1");
  });

  it("user cancelled the prompt: fingerprint sign-in isn't enabled and it's not an error", async () => {
    expect(await fp.enableFingerprint("p1", "x", "r", sealer({ message: "User canceled", code: "userCancel" }))).toBe(
      false,
    );
    expect(fp.fingerprintOn("p1")).toBe(false);
  });

  it("cancelling on the sign-in screen just returns null and keeps the stored data", async () => {
    await fp.enableFingerprint("p1", "x", "r", sealer());
    expect(await fp.passwordByFingerprint("p1", "r", sealer("The system canceled authentication"))).toBeNull();
    expect(fp.fingerprintOn("p1")).toBe(true);
  });

  it("a new fingerprint on the phone invalidated the key: stored data is wiped and the password is required", async () => {
    await fp.enableFingerprint("p1", "x", "r", sealer());
    await expect(
      fp.passwordByFingerprint(
        "p1",
        "r",
        sealer("Failed to initialize the cipher: KeyPermanentlyInvalidatedException"),
      ),
    ).rejects.toBeInstanceOf(fp.FingerprintReset);
    expect(fp.fingerprintOn("p1")).toBe(false);
  });

  it("when not enabled, the fingerprint isn't requested", async () => {
    const cipher = vi.fn(sealer());
    expect(await fp.passwordByFingerprint("p1", "r", cipher)).toBeNull();
    expect(cipher).not.toHaveBeenCalled();
  });

  it("profiles are independent", async () => {
    await fp.enableFingerprint("p1", "a", "r", sealer());
    expect(fp.fingerprintOn("p2")).toBe(false);
  });

  it("offer: only on Android with fingerprints, and not after a decline", async () => {
    expect(await fp.fingerprintAvailable(false)).toBe(false);
    expect(await fp.fingerprintAvailable(true)).toBe(true);
    status.mockResolvedValue({ isAvailable: false, biometryType: 0 });
    expect(await fp.fingerprintAvailable(true)).toBe(false);
    expect(await fp.shouldOfferFingerprint("p1", async () => true)).toBe(true);
    fp.declineFingerprint("p1");
    expect(await fp.shouldOfferFingerprint("p1", async () => true)).toBe(false);
    expect(await fp.shouldOfferFingerprint("p2", async () => false)).toBe(false);
  });

  it("enabling after a decline clears the decline", async () => {
    fp.declineFingerprint("p1");
    await fp.enableFingerprint("p1", "a", "r", sealer());
    fp.forgetFingerprint("p1");
    expect(await fp.shouldOfferFingerprint("p1", async () => true)).toBe(true);
  });
});
