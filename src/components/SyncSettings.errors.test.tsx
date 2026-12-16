// Sync status is re-read every five seconds: the same error yields a single message.
import { act, render } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

const app = {
  fail: vi.fn(),
  toast: vi.fn(),
  settings: {},
  setSetting: vi.fn(async () => {}),
  appSettings: { uiLang: "uk", closeToTray: false, theme: "light" },
  updateAppSettings: vi.fn(async () => {}),
};
vi.mock("../state/app", () => ({ useApp: () => app }));
vi.mock("@tauri-apps/api/core", async (orig) => ({
  ...(await orig<typeof import("@tauri-apps/api/core")>()),
  isTauri: () => true,
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("@tauri-apps/plugin-autostart", () => ({
  isEnabled: vi.fn(async () => false),
  enable: vi.fn(),
  disable: vi.fn(),
}));
vi.mock("../lib/platform", () => ({ isAndroid: () => true }));
const api = {
  syncStatus: vi.fn(async () => {
    throw new Error("профіль заблоковано");
  }),
  syncDefaultName: vi.fn(async () => "my-pc"),
};
vi.mock("../api", () => ({ api }));
const { SyncSettings } = await import("./SyncSettings");

describe("sync status error", () => {
  it("repeats — one message, not one every five seconds", async () => {
    vi.useFakeTimers();
    try {
      render(<SyncSettings />);
      for (let i = 0; i < 4; i++) await act(() => vi.advanceTimersByTimeAsync(5000));
      expect(api.syncStatus.mock.calls.length).toBeGreaterThanOrEqual(4);
      expect(app.fail).toHaveBeenCalledTimes(1);
    } finally {
      vi.useRealTimers();
    }
  });
});
