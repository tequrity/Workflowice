// Seamless restart after an update: state that isn't otherwise persisted survives the restart via the encrypted profile
// settings, once, without mixing profiles.
import { act, render, renderHook, screen, waitFor } from "@testing-library/react";
import { useState } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const store: Record<string, unknown> = {};
const api = {
  settings: vi.fn(async () => ({ ...store })),
  setSetting: vi.fn(async (k: string, v: unknown) => {
    if (v == null) delete store[k];
    else store[k] = v;
  }),
  profiles: vi.fn(async () => ({ profiles: [] })),
  appSettings: vi.fn(async () => ({ uiLang: "uk", theme: "system" })),
  setAppSettings: vi.fn(async () => {}),
};
vi.mock("../api", async (orig) => ({ ...(await orig<typeof import("../api")>()), api }));
const { AppProvider, useApp } = await import("../state/app");
const { SNAPSHOT_KEY, recall, remember, restore, snapshot } = await import("./snapshot");

const me = { id: "p1", name: "Тестер", login: "t" } as never;

beforeEach(() => {
  for (const k of Object.keys(store)) delete store[k];
  vi.clearAllMocks();
  restore(null);
});

describe("state snapshot", () => {
  it("empty state is not saved, and the snapshot holds only what was remembered", () => {
    remember("chatDraft", "недописане");
    remember("page", "notes");
    remember("chatDraft", "");
    expect(snapshot()).toEqual({ page: "notes" });
  });
  it("restoring replaces the previous session's state instead of merging", () => {
    remember("chatDraft", "з іншого профілю");
    restore({ page: "flow" });
    expect(recall("chatDraft")).toBeUndefined();
    expect(recall("page")).toBe("flow");
    restore("печиво");
    expect(snapshot()).toEqual({});
  });
});

describe("login after an update", () => {
  it("opens the same page with the same drafts and clears the snapshot, so the next login is normal", async () => {
    store[SNAPSHOT_KEY] = { page: "notes", chatDraft: "Рецепт випічки — до", settingsTab: "sync" };
    const { result } = renderHook(() => useApp(), { wrapper: AppProvider });
    act(() => result.current.setMe(me));
    await waitFor(() => expect(result.current.page).toBe("notes"));
    expect(recall("chatDraft")).toBe("Рецепт випічки — до");
    expect(recall("settingsTab")).toBe("sync");
    expect(store[SNAPSHOT_KEY]).toBeUndefined();
    expect(result.current.settings[SNAPSHOT_KEY]).toBeUndefined();

    act(() => result.current.setMe(null));
    act(() => result.current.setMe(me));
    await waitFor(() => expect(api.settings).toHaveBeenCalledTimes(2));
    expect(result.current.page).toBe("chat");
    expect(recall("chatDraft")).toBeUndefined();
  });
});

describe("draft on a page opened before restoring", () => {
  it("the page remounts and picks up the restored draft instead of staying empty", async () => {
    store[SNAPSHOT_KEY] = { page: "chat", chatDraft: "Рецепт випічки — до" };
    // Like the chat: the draft is read once, on mount.
    const Draft = () => {
      const [d] = useState(() => recall<string>("chatDraft") ?? "");
      return <output>{d || "порожньо"}</output>;
    };
    let app!: ReturnType<typeof useApp>;
    const Page = () => {
      app = useApp();
      return <Draft key={app.restored} />;
    };
    render(
      <AppProvider>
        <Page />
      </AppProvider>,
    );
    expect(screen.getByText("порожньо")).toBeInTheDocument();
    act(() => app.setMe(me));
    await screen.findByText("Рецепт випічки — до");
  });
});

describe("setting not saved", () => {
  it("an error is shown and the saved value is restored on screen", async () => {
    store.statsView = "week";
    const { result } = renderHook(() => useApp(), { wrapper: AppProvider });
    act(() => result.current.setMe(me));
    await waitFor(() => expect(result.current.settings.statsView).toBe("week"));
    api.setSetting.mockRejectedValueOnce(new Error("диск переповнено"));
    await act(() => result.current.setSetting("statsView", "month"));
    expect(result.current.settings.statsView).toBe("week");
    expect(result.current.toasts.some((t) => /диск переповнено/.test(t.text))).toBe(true);
  });
});
