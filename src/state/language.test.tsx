// Interface language before the user has chosen one: the system language, or English when it isn't supported.
import { renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const api = {
  appInfo: vi.fn(async () => ({})),
  settings: vi.fn(async () => ({})),
  setSetting: vi.fn(async () => {}),
  profiles: vi.fn(async () => ({ profiles: [] as unknown[], lastProfile: null, unlocked: null })),
  resume: vi.fn(async () => null),
  appSettings: vi.fn(async () => ({ uiLang: "", closeToTray: true, theme: "system" })),
  setAppSettings: vi.fn<(a: { uiLang: string }) => Promise<void>>(async () => {}),
};
let core = true;
vi.mock("@tauri-apps/api/core", async (orig) => ({ ...(await orig<object>()), isTauri: () => core }));
vi.mock("@tauri-apps/api/event", () => ({ listen: async () => () => {} }));
vi.mock("../api", async (orig) => ({ ...(await orig<typeof import("../api")>()), api }));

const systemIs = (...langs: string[]) => vi.spyOn(window.navigator, "languages", "get").mockReturnValue(langs);
/** The app module is loaded anew: the language shown before the core answers is decided at start. */
const start = async () => {
  vi.resetModules();
  const { AppProvider, useApp } = await import("./app");
  return renderHook(() => useApp(), { wrapper: AppProvider }).result;
};

beforeEach(() => {
  core = true;
  vi.clearAllMocks();
});
afterEach(() => vi.restoreAllMocks());

describe("language on the first launch", () => {
  it.each([
    ["pl-PL", "en"],
    ["uk-UA", "uk"],
    ["de-AT", "de"],
  ])("system %s: the interface is in %s and the choice is saved", async (sys, want) => {
    systemIs(sys);
    const app = await start();
    await waitFor(() => expect(api.setAppSettings).toHaveBeenCalled());
    expect(api.setAppSettings.mock.calls[0][0].uiLang).toBe(want);
    expect(app.current.lang).toBe(want);
  });

  it("a saved choice wins over the system language and isn't rewritten", async () => {
    systemIs("pl-PL");
    api.appSettings.mockResolvedValueOnce({ uiLang: "uk", closeToTray: true, theme: "system" });
    const app = await start();
    await waitFor(() => expect(app.current.lang).toBe("uk"));
    expect(api.setAppSettings).not.toHaveBeenCalled();
  });

  it.each([
    ["pl-PL", "en"],
    ["uk-UA", "uk"],
  ])("before the core answers, system %s already gives %s", async (sys, want) => {
    core = false;
    systemIs(sys);
    expect((await start()).current.lang).toBe(want);
  });
});
