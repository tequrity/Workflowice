import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { scanQr, type ScanResult } from "./scan";

const t = ((key: string) => key) as Parameters<typeof scanQr>[0];
const start = vi.fn<Window["WfScan"]["start"]>();
const answer = (result: ScanResult) => window.__wfScan!(result);

beforeEach(() => {
  window.WfScan = { start };
});
afterEach(() => {
  start.mockReset();
  delete window.__wfScan;
});

describe("scanning a QR code on the phone", () => {
  it("opens the camera screen with the explanation, the cancel label and the app theme", async () => {
    const scan = scanQr(t, true);
    expect(start).toHaveBeenCalledWith("sync.scanHint", "common.cancel", true);
    answer({ outcome: "cancelled" });
    await scan;
  });

  it("returns the text of the code", async () => {
    const scan = scanQr(t, false);
    answer({ outcome: "scanned", text: "wfsync1p:qr" });
    expect(await scan).toBe("wfsync1p:qr");
  });

  it("returns nothing when the camera is closed without scanning", async () => {
    const scan = scanQr(t, false);
    answer({ outcome: "cancelled" });
    expect(await scan).toBeNull();
  });

  it.each([
    ["denied", "sync.scanDenied"],
    ["unavailable", "sync.scanNoCamera"],
  ] as const)("explains the outcome “%s”", async (outcome, key) => {
    const scan = scanQr(t, false);
    answer({ outcome });
    await expect(scan).rejects.toThrow(key);
  });

  it("a double tap opens one camera screen, and the next scan works again", async () => {
    const first = scanQr(t, false);
    expect(await scanQr(t, false)).toBeNull();
    expect(start).toHaveBeenCalledTimes(1);
    answer({ outcome: "scanned", text: "one" });
    expect(await first).toBe("one");
    const next = scanQr(t, false);
    answer({ outcome: "scanned", text: "two" });
    expect(await next).toBe("two");
  });

  it("a camera screen that fails to open does not block the next scan", async () => {
    start.mockImplementationOnce(() => {
      throw new Error("bridge");
    });
    await expect(scanQr(t, false)).rejects.toThrow("bridge");
    expect(window.__wfScan).toBeUndefined();
  });
});
