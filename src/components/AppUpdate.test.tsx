import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const app = {
  toast: vi.fn(),
  fail: vi.fn(),
  settings: {} as Record<string, unknown>,
  setSetting: vi.fn(async (k: string, v: unknown) => {
    app.settings = { ...app.settings, [k]: v };
  }),
};
vi.mock("../state/app", () => ({ useApp: () => app }));
const api = {
  appUpdateCheck: vi.fn(),
  appUpdateInstall: vi.fn(async () => {}),
  desktopUpdateCheck: vi.fn(),
  desktopUpdateInstall: vi.fn(async () => {}),
  setSetting: vi.fn(async () => {}),
  syncStatus: vi.fn(async () => ({ connected: true, source: null })),
};
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));
vi.mock("../api", () => ({ api, errorMessage: (e: Error) => e.message }));
const platform = { android: true };
vi.mock("../lib/platform", () => ({ isAndroid: () => platform.android }));
const { AppUpdate, UpdateWatcher } = await import("./AppUpdate");
const { remember, restore, SNAPSHOT_KEY } = await import("../lib/snapshot");

beforeEach(() => {
  vi.clearAllMocks();
  localStorage.clear();
  app.settings = {};
  platform.android = true;
  api.syncStatus.mockResolvedValue({ connected: true, source: null });
});

describe("phone app update", () => {
  it("newer available: version, size, Auto Blocker hint and update button", async () => {
    api.appUpdateCheck.mockResolvedValue({ version: "0.44.0", size: 20 * 1048576 });
    render(<AppUpdate current="0.43.0" />);
    expect(await screen.findByText(/Є нова версія 0.44.0 \(20.0 МБ\)/)).toBeTruthy();
    expect(screen.getByText(/Auto Blocker/)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /Завантажити й оновити/ }));
    await waitFor(() => expect(api.appUpdateInstall).toHaveBeenCalled());
    expect((await screen.findByRole("status")).textContent).toMatch(/Workflowice-update\.apk/);
  });

  it("no newer version: says so", async () => {
    api.appUpdateCheck.mockResolvedValue(null);
    render(<AppUpdate current="0.43.0" />);
    expect(await screen.findByText(/найновішу версію 0.43.0/)).toBeTruthy();
  });

  it("download error (SHA-256 mismatch) is shown to the user and the button is enabled again", async () => {
    api.appUpdateCheck.mockResolvedValue({ version: "0.44.0", size: 1 });
    api.appUpdateInstall.mockRejectedValueOnce(new Error("не збігається"));
    render(<AppUpdate current="0.43.0" />);
    fireEvent.click(await screen.findByRole("button", { name: /Завантажити й оновити/ }));
    expect((await screen.findByRole("alert")).textContent).toBe("не збігається");
    expect(screen.queryByRole("status")).toBeNull();
    expect((screen.getByRole("button", { name: /Завантажити й оновити/ }) as HTMLButtonElement).disabled).toBe(false);
  });

  it("the reminder appears once per version, not on every open", async () => {
    api.appUpdateCheck.mockResolvedValue({ version: "0.44.0", size: 1 });
    const first = render(<UpdateWatcher />);
    await waitFor(() => expect(app.toast).toHaveBeenCalledTimes(1));
    first.unmount();
    render(<UpdateWatcher />);
    await waitFor(() => expect(api.appUpdateCheck).toHaveBeenCalledTimes(2));
    expect(app.toast).toHaveBeenCalledTimes(1);
  });
});

describe("desktop app update via the server", () => {
  beforeEach(() => {
    platform.android = false;
  });

  it("on desktop it requests its own package kind, not an APK", async () => {
    api.desktopUpdateCheck.mockResolvedValue(null);
    render(<AppUpdate current="0.46.0" />);
    expect(await screen.findByText(/найновішу версію 0.46.0/)).toBeTruthy();
    expect(api.appUpdateCheck).not.toHaveBeenCalled();
  });

  it("newer available: the button installs it, explaining the admin password and restart", async () => {
    api.desktopUpdateCheck.mockResolvedValue({ version: "0.47.0", installable: true });
    render(<AppUpdate current="0.46.0" />);
    expect(await screen.findByText(/Є нова версія 0.47.0\./)).toBeTruthy();
    expect(screen.getByText(/перезапуститься/)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /Завантажити й оновити/ }));
    await waitFor(() => expect(api.desktopUpdateInstall).toHaveBeenCalled());
  });

  it("an installation that did not finish is explained after the restart", async () => {
    api.desktopUpdateCheck.mockResolvedValue({ version: "0.60.0", installable: true, tried: true });
    render(<AppUpdate current="0.59.1" />);
    expect((await screen.findByRole("alert")).textContent).toMatch(/0\.60\.0 не встановилася/);
  });

  it("portable build only notifies, no button", async () => {
    api.desktopUpdateCheck.mockResolvedValue({ version: "0.47.0", installable: false });
    render(<AppUpdate current="0.46.0" />);
    expect(await screen.findByText(/Є нова версія 0.47.0\./)).toBeTruthy();
    expect(screen.getByText(/Портативна версія/)).toBeTruthy();
    expect(screen.queryByRole("button", { name: /Завантажити й оновити/ })).toBeNull();
  });

  it("on desktop the reminder is also once per version", async () => {
    api.desktopUpdateCheck.mockResolvedValue({ version: "0.47.0", installable: true });
    render(<UpdateWatcher />);
    await waitFor(() => expect(app.toast).toHaveBeenCalledTimes(1));
    expect(api.appUpdateCheck).not.toHaveBeenCalled();
  });
});

describe("seamless restart", () => {
  it("state is saved to the profile before installing, so the user lands in the same place after restart", async () => {
    platform.android = false;
    restore(null);
    remember("page", "flow");
    remember("chatDraft", "недописане");
    api.desktopUpdateCheck.mockResolvedValue({ version: "0.48.0", installable: true });
    render(<AppUpdate current="0.47.0" />);
    fireEvent.click(await screen.findByRole("button", { name: /Завантажити й оновити/ }));
    await waitFor(() => expect(api.desktopUpdateInstall).toHaveBeenCalled());
    expect(api.setSetting).toHaveBeenCalledWith(SNAPSHOT_KEY, { page: "flow", chatDraft: "недописане" });
    expect(api.setSetting.mock.invocationCallOrder[0]).toBeLessThan(
      api.desktopUpdateInstall.mock.invocationCallOrder[0],
    );
  });
});

describe("what About shows when there is no update source", () => {
  it('sync not connected: says so instead of "latest installed"', async () => {
    platform.android = false;
    api.syncStatus.mockResolvedValue({ connected: false, source: null });
    render(<AppUpdate current="0.47.0" />);
    expect(await screen.findByText(/Перевіряти оновлення ніде/)).toBeTruthy();
    expect(screen.queryByText(/найновішу/)).toBeNull();
    expect(api.desktopUpdateCheck).not.toHaveBeenCalled();
  });
  it("sync not connected, but GitHub is allowed: checks there", async () => {
    platform.android = false;
    api.syncStatus.mockResolvedValue({ connected: false, source: null });
    app.settings = { updateGithub: true };
    api.desktopUpdateCheck.mockResolvedValue({ version: "0.60.0", installable: true });
    render(<AppUpdate current="0.59.1" />);
    expect(await screen.findByText(/Є нова версія 0.60.0/)).toBeTruthy();
  });
  it("GitHub is off until the user turns it on, and the proxy field appears only then", async () => {
    platform.android = false;
    api.desktopUpdateCheck.mockResolvedValue(null);
    const { rerender } = render(<AppUpdate current="0.59.1" />);
    const toggle = await screen.findByRole("checkbox", { name: /GitHub/ });
    expect((toggle as HTMLInputElement).checked).toBe(false);
    expect(screen.queryByPlaceholderText(/socks5/)).toBeNull();
    fireEvent.click(toggle);
    expect(app.setSetting).toHaveBeenCalledWith("updateGithub", true);
    rerender(<AppUpdate current="0.59.1" />);
    const proxy = screen.getByPlaceholderText(/socks5/);
    fireEvent.change(proxy, { target: { value: " socks5://127.0.0.1:9050 " } });
    fireEvent.blur(proxy);
    expect(app.setSetting).toHaveBeenCalledWith("updateProxy", "socks5://127.0.0.1:9050");
  });
  it('check failed: explanation and "Check again"', async () => {
    platform.android = false;
    api.desktopUpdateCheck.mockRejectedValueOnce(new Error("offline")).mockResolvedValueOnce(null);
    render(<AppUpdate current="0.47.0" />);
    fireEvent.click(await screen.findByRole("button", { name: "Перевірити ще раз" }));
    expect(await screen.findByText(/найновішу версію 0.47.0/)).toBeTruthy();
  });
});
