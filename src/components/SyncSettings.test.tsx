import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { HubFirewall, HubStatus, SyncView } from "../api";
import type { ScanResult } from "../lib/scan";

const app = {
  fail: vi.fn(),
  toast: vi.fn(),
  settings: {} as Record<string, unknown>,
  setSetting: vi.fn(async (k: string, v: unknown) => {
    app.settings[k] = v;
  }),
  appSettings: { uiLang: "uk", closeToTray: false, theme: "light" },
  updateAppSettings: vi.fn(async () => {}),
  dark: false,
};
vi.mock("../state/app", () => ({ useApp: () => app }));
const api = {
  syncStatus: vi.fn<() => Promise<SyncView>>(),
  syncDefaultName: vi.fn(async () => "my-pc"),
  syncDirectSet: vi.fn(async () => undefined),
  syncConnect: vi.fn(async () => true),
  syncRescan: vi.fn(async (): Promise<"addresses" | "reconnected"> => "addresses"),
  syncDiagnose: vi.fn(async () => [
    { addr: "192.168.1.20:41837", result: { kind: "refused" } },
    { addr: "10.8.0.2:443", result: { kind: "timeout" } },
  ]),
  syncDevices: vi.fn(async () => ({
    me: "d1",
    devices: [
      { id: "d1", name: "ПК", createdAt: 0, seenAt: Date.now(), revoked: false },
      { id: "d2", name: "Телефон", createdAt: 0, seenAt: Date.now(), revoked: false },
    ],
  })),
  syncPair: vi.fn(async () => ({ text: "wfsync1p:x", svg: "<svg></svg>" })),
  syncRecoveryKey: vi.fn(async () => "AAAA-BBBB"),
  syncNow: vi.fn(async () => {}),
  syncSetRecovery: vi.fn(async () => {}),
  syncRevoke: vi.fn(async () => {}),
  syncLinkAddresses: vi.fn<(line: string) => Promise<string[]>>(async () => ["192.168.1.10:41837"]),
  syncDisconnect: vi.fn(async () => {}),
  syncCopiedDismiss: vi.fn(async () => {}),
  hubStatus: vi.fn<() => Promise<HubStatus>>(),
  hubEnable: vi.fn(async () => hubOn),
  hubDisable: vi.fn(async () => hubOff),
  hubReissue: vi.fn(async () => hubOn),
  hubSetAddresses: vi.fn(async () => hubOn),
  hubSetPort: vi.fn(async () => hubOn),
  hubPair: vi.fn(async () => ({ text: "wfsync1p:hub", svg: "<svg></svg>" })),
  hubFirewall: vi.fn<() => Promise<HubFirewall>>(async () => ({ port: 41837, kind: "none", allow: null, undo: null })),
  hubAppPublish: vi.fn<(path: string) => Promise<HubStatus>>(async () => ({
    ...hubOn,
    app: { version: "0.45.1", versionCode: 45001, size: 22_700_000 },
  })),
  hubAppRemove: vi.fn(async () => hubOn),
};
vi.mock("../api", () => ({ api }));
const platform = { android: false };
vi.mock("../lib/platform", () => ({ isAndroid: () => platform.android }));
/** The native camera screen answers at once with the given result. */
const cameraAnswers = (result: ScanResult) => {
  window.WfScan = { start: vi.fn(() => window.__wfScan!(result)) };
};
const pickFile = vi.fn<(o: unknown) => Promise<string | null>>();
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: pickFile }));
const autostart = { on: false };
vi.mock("@tauri-apps/plugin-autostart", () => ({
  isEnabled: vi.fn(async () => autostart.on),
  enable: vi.fn(async () => {
    autostart.on = true;
  }),
  disable: vi.fn(async () => {
    autostart.on = false;
  }),
}));
const { SyncSettings } = await import("./SyncSettings");

const off: SyncView = {
  connected: false,
  server: null,
  addresses: [],
  device: null,
  pending: 0,
  state: "off",
  message: null,
  lastOk: null,
  filesLeft: 0,
};
const on: SyncView = {
  connected: true,
  server: "sync.example",
  addresses: ["192.168.1.10:8443"],
  device: "ПК",
  pending: 3,
  state: "ok",
  message: null,
  lastOk: Date.now(),
  filesLeft: 0,
};

const hubOff: HubStatus = {
  mode: "off",
  enabled: false,
  running: false,
  name: null,
  port: null,
  portManual: false,
  addresses: [],
  manualAddresses: [],
  fingerprint: null,
  portChanged: null,
  error: null,
  app: null,
};
const hubOn: HubStatus = {
  mode: "hub",
  enabled: true,
  running: true,
  name: "pc-3f9c2a1d.wf-direct",
  port: 41837,
  portManual: false,
  addresses: ["10.8.0.2:41837", "192.168.1.20:41837"],
  manualAddresses: ["10.8.0.2"],
  fingerprint: "4F9A 21C7 0BE3 58D2",
  portChanged: null,
  error: null,
  app: null,
};
const sharing: SyncView = {
  ...on,
  server: "pc-3f9c2a1d.wf-direct",
  addresses: ["127.0.0.1:41837"],
  pending: 0,
  source: "hub",
};

beforeEach(() => {
  vi.clearAllMocks();
  localStorage.clear();
  platform.android = false;
  app.settings = {};
  app.appSettings.closeToTray = false;
  autostart.on = false;
  api.hubStatus.mockResolvedValue(hubOff);
  api.hubFirewall.mockResolvedValue({ port: 41837, kind: "none", allow: null, undo: null });
});

describe("Settings -> Sync", () => {
  it("off: connect via a server string; device name prefilled from the computer name", async () => {
    api.syncStatus.mockResolvedValue(off);
    render(<SyncSettings />);
    const field = await screen.findByPlaceholderText("wfsync1:…");
    await waitFor(() => expect(screen.getByDisplayValue("my-pc")).toBeTruthy());
    const btn = screen.getByRole("button", { name: /Підключити/ }) as HTMLButtonElement;
    fireEvent.change(field, { target: { value: "https://sync.example" } });
    expect(btn.disabled).toBe(true);
    expect(screen.getByText(/починається з wfsync1:/)).toBeTruthy();
    fireEvent.change(field, { target: { value: "wfsync1:abc" } });
    expect(screen.getByText(/Ключ відновлення синхронізації \(якщо/)).toBeTruthy();
    fireEvent.click(btn);
    await waitFor(() => expect(api.syncConnect).toHaveBeenCalledWith("wfsync1:abc", "my-pc", ""));
  });

  it("a QR string from another device doesn't ask for the recovery key - the key is already in it", async () => {
    api.syncStatus.mockResolvedValue(off);
    render(<SyncSettings />);
    fireEvent.change(await screen.findByPlaceholderText("wfsync1:…"), { target: { value: "wfsync1p:abc" } });
    expect(screen.queryByText(/Ключ відновлення синхронізації \(якщо/)).toBeNull();
  });

  it("connected: status, server, send queue and devices; can't revoke itself", async () => {
    api.syncStatus.mockResolvedValue(on);
    render(<SyncSettings />);
    expect(await screen.findByText(/Синхронізовано/)).toBeTruthy();
    expect(screen.getByText(/sync\.example/)).toBeTruthy();
    expect(screen.getByText(/чекають відправки: 3/)).toBeTruthy();
    await screen.findByText("Телефон");
    expect(screen.getAllByRole("button", { name: /Відкликати/ })).toHaveLength(1);
    // Clicking the list's title revokes nothing (inside a <label> such a click would press the first button).
    fireEvent.click(screen.getByText("Пристрої"));
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("the direct connection is off by default and turns on with the switch", async () => {
    api.syncStatus.mockResolvedValue({ ...on, direct: { state: "off", relay: null } });
    render(<SyncSettings />);
    const sw = await screen.findByRole("checkbox", { name: /Пряме з'єднання/ });
    expect((sw as HTMLInputElement).checked).toBe(false);
    fireEvent.click(sw);
    await waitFor(() => expect(api.syncDirectSet).toHaveBeenCalledWith(true));
  });

  it("the direct connection says whether it goes directly or through a relay, and which one", async () => {
    api.syncStatus.mockResolvedValue({ ...on, direct: { state: "relay", relay: "public" } });
    const { unmount } = render(<SyncSettings />);
    expect(await screen.findByText("Зв'язок через ретранслятор: публічний ретранслятор iroh")).toBeTruthy();
    unmount();
    api.syncStatus.mockResolvedValue({ ...on, direct: { state: "direct", relay: "https://relay.example.lan/" } });
    render(<SyncSettings />);
    expect(
      await screen.findByText(/Зв'язок напряму · власний ретранслятор https:\/\/relay\.example\.lan/),
    ).toBeTruthy();
  });

  it("a server without the direct connection is named, not left waiting", async () => {
    api.syncStatus.mockResolvedValue({ ...on, direct: { state: "unsupported", relay: null } });
    render(<SyncSettings />);
    expect(await screen.findByText(/Сервер не пропонує прямого з'єднання/)).toBeTruthy();
  });

  it("the new-device QR isn't regenerated when the page refreshes status", async () => {
    api.syncStatus.mockResolvedValue(on);
    const { rerender } = render(<SyncSettings />);
    fireEvent.click(await screen.findByRole("button", { name: /Додати пристрій/ }));
    await waitFor(() => expect(api.syncPair).toHaveBeenCalledTimes(1));
    for (let i = 0; i < 3; i++)
      await act(async () => {
        rerender(<SyncSettings />);
      });
    expect(api.syncPair).toHaveBeenCalledTimes(1);
  });

  it("key required: recovery key field, other actions unavailable", async () => {
    api.syncStatus.mockResolvedValue({ ...on, state: "needsKey" });
    render(<SyncSettings />);
    expect(await screen.findByText("Потрібен ключ відновлення")).toBeTruthy();
    expect((screen.getByRole("button", { name: /Додати пристрій/ }) as HTMLButtonElement).disabled).toBe(true);
  });
});

describe("Sync on the phone: QR from the desktop", () => {
  it("on desktop there's no scan button", async () => {
    api.syncStatus.mockResolvedValue(off);
    render(<SyncSettings />);
    await screen.findByPlaceholderText("wfsync1:…");
    expect(screen.queryByRole("button", { name: /Сканувати QR/ })).toBeNull();
  });

  it("on Android a pairing QR from the desktop connects right away, without an extra tap", async () => {
    platform.android = true;
    api.syncStatus.mockResolvedValue(off);
    cameraAnswers({ outcome: "scanned", text: "wfsync1p:qr" });
    render(<SyncSettings />);
    await waitFor(() => expect(screen.getByDisplayValue("my-pc")).toBeTruthy());
    fireEvent.click(await screen.findByRole("button", { name: /Сканувати QR з ПК/ }));
    await waitFor(() => expect(api.syncConnect).toHaveBeenCalledWith("wfsync1p:qr", "my-pc", undefined));
  });

  describe("Android 17 keeps the app out of the local network", () => {
    const net = { granted: false, allow: true };
    beforeEach(() => {
      platform.android = true;
      Object.assign(net, { granted: false, allow: true });
      window.WfLocalNetwork = {
        granted: () => net.granted,
        ask: () => {
          net.granted = net.allow;
          window.__wfLocalNetwork!({ granted: net.allow, blocked: false });
        },
        openSettings: vi.fn(),
      };
    });
    afterEach(() => delete window.WfLocalNetwork);
    const scan = async () => {
      api.syncStatus.mockResolvedValue(off);
      cameraAnswers({ outcome: "scanned", text: "wfsync1p:qr" });
      render(<SyncSettings />);
      await waitFor(() => expect(screen.getByDisplayValue("my-pc")).toBeTruthy());
      fireEvent.click(await screen.findByRole("button", { name: /Сканувати QR з ПК/ }));
    };

    it("connecting to a PC explains, asks and then connects", async () => {
      await scan();
      fireEvent.click(await screen.findByRole("button", { name: "Далі" }));
      await waitFor(() => expect(api.syncConnect).toHaveBeenCalledWith("wfsync1p:qr", "my-pc", undefined));
    });

    it("after a refusal doesn't try in vain and says how to allow it", async () => {
      net.allow = false;
      await scan();
      fireEvent.click(await screen.findByRole("button", { name: "Далі" }));
      expect(await screen.findByTestId("local-network-off")).toBeTruthy();
      expect(api.syncConnect).not.toHaveBeenCalled();
    });

    it("a public server is contacted without any question", async () => {
      api.syncLinkAddresses.mockResolvedValueOnce(["203.0.113.7:443"]);
      await scan();
      await waitFor(() => expect(api.syncConnect).toHaveBeenCalled());
      expect(screen.queryByText("Доступ до локальної мережі")).toBeNull();
    });

    it("a server with a public address too is still contacted after a refusal", async () => {
      net.allow = false;
      api.syncLinkAddresses.mockResolvedValueOnce(["203.0.113.7:443", "192.168.1.10:443"]);
      await scan();
      fireEvent.click(await screen.findByRole("button", { name: "Далі" }));
      await waitFor(() => expect(api.syncConnect).toHaveBeenCalled());
    });

    it("an existing connection to a private address shows the notice until access is given", async () => {
      api.syncStatus.mockResolvedValue({ ...on, source: "pc" });
      render(<SyncSettings />);
      const notice = await screen.findByTestId("local-network-off");
      fireEvent.click(within(notice).getByRole("button", { name: "Дозволити доступ" }));
      await waitFor(() => expect(screen.queryByTestId("local-network-off")).toBeNull());
      expect(api.syncNow).toHaveBeenCalled();
    });
  });

  it("camera closed without scanning - nothing happens", async () => {
    platform.android = true;
    api.syncStatus.mockResolvedValue(off);
    cameraAnswers({ outcome: "cancelled" });
    render(<SyncSettings />);
    fireEvent.click(await screen.findByRole("button", { name: /Сканувати QR з ПК/ }));
    await waitFor(() => expect(window.WfScan.start).toHaveBeenCalled());
    expect(api.syncConnect).not.toHaveBeenCalled();
    expect(app.fail).not.toHaveBeenCalled();
  });

  it("a QR that isn't a pairing code never connects - it is shown as a wrong string", async () => {
    platform.android = true;
    api.syncStatus.mockResolvedValue(off);
    cameraAnswers({ outcome: "scanned", text: "https://example.com/wfsync1p:x" });
    render(<SyncSettings />);
    fireEvent.click(await screen.findByRole("button", { name: /Сканувати QR з ПК/ }));
    expect(await screen.findByText(/починається з wfsync1:/)).toBeTruthy();
    expect(api.syncConnect).not.toHaveBeenCalled();
  });

  it.each([
    ["denied", /Дозвольте камеру/],
    ["unavailable", /Камера недоступна/],
  ] as const)("camera %s - the reason is named and the string can still be pasted", async (outcome, reason) => {
    platform.android = true;
    api.syncStatus.mockResolvedValue(off);
    cameraAnswers({ outcome });
    render(<SyncSettings />);
    await waitFor(() => expect(screen.getByDisplayValue("my-pc")).toBeTruthy());
    fireEvent.click(await screen.findByRole("button", { name: /Сканувати QR з ПК/ }));
    await waitFor(() => expect(app.fail).toHaveBeenCalled());
    const message = String((app.fail.mock.calls[0][0] as Error).message);
    expect(message).toMatch(reason);
    expect(message).toMatch(/вставте рядок підключення вручну/);
    fireEvent.change(screen.getByPlaceholderText("wfsync1:…"), { target: { value: "wfsync1p:typed" } });
    fireEvent.click(screen.getByRole("button", { name: /Підключити/ }));
    await waitFor(() => expect(api.syncConnect).toHaveBeenCalledWith("wfsync1p:typed", "my-pc", undefined));
  });
});

describe("This desktop hosts sync", () => {
  it("not connected: desktop offers two paths - connect or host; hosting is enabled in one tap with the device name", async () => {
    api.syncStatus.mockResolvedValue(off);
    render(<SyncSettings />);
    await waitFor(() => expect(screen.getByDisplayValue("my-pc")).toBeTruthy());
    expect(screen.getByRole("region", { name: "Підключитись до сервера або ПК" })).toBeTruthy();
    expect(screen.getByRole("region", { name: "Цей ПК роздає синхронізацію" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /Увімкнути роздачу/ }));
    await waitFor(() => expect(api.hubEnable).toHaveBeenCalledWith("my-pc"));
  });

  it("Android has no hosting - and the core isn't asked about it", async () => {
    platform.android = true;
    api.syncStatus.mockResolvedValue(off);
    render(<SyncSettings />);
    await screen.findByPlaceholderText("wfsync1:…");
    expect(screen.queryByText("Цей ПК роздає синхронізацію")).toBeNull();
    expect(screen.queryByRole("button", { name: /Увімкнути роздачу/ })).toBeNull();
    expect(api.hubStatus).not.toHaveBeenCalled();
  });

  it("after enabling, offers tray and autostart once; not the second time", async () => {
    api.syncStatus.mockResolvedValue(off);
    const { unmount } = render(<SyncSettings />);
    fireEvent.click(await screen.findByRole("button", { name: /Увімкнути роздачу/ }));
    expect(await screen.findByText("Щоб роздача не зупинялась")).toBeTruthy();
    expect(app.setSetting).toHaveBeenCalledWith("hubKeepAsked", true);
    fireEvent.click(screen.getByRole("checkbox", { name: /залишатися в треї/ }));
    expect(app.updateAppSettings).toHaveBeenCalledWith({ closeToTray: true });
    fireEvent.click(screen.getByRole("button", { name: "Готово" }));
    unmount();
    render(<SyncSettings />);
    fireEvent.click(await screen.findByRole("button", { name: /Увімкнути роздачу/ }));
    await waitFor(() => expect(api.hubEnable).toHaveBeenCalledTimes(2));
    expect(screen.queryByText("Щоб роздача не зупинялась")).toBeNull();
  });

  it("tray and autostart already enabled - no offer", async () => {
    app.appSettings.closeToTray = true;
    autostart.on = true;
    api.syncStatus.mockResolvedValue(off);
    render(<SyncSettings />);
    fireEvent.click(await screen.findByRole("button", { name: /Увімкнути роздачу/ }));
    await waitFor(() => expect(api.hubEnable).toHaveBeenCalled());
    await act(async () => {});
    expect(screen.queryByText("Щоб роздача не зупинялась")).toBeNull();
  });

  it("hosting: status, addresses, fingerprint, devices; 'Add device' takes the QR from the host", async () => {
    api.syncStatus.mockResolvedValue(sharing);
    api.hubStatus.mockResolvedValue(hubOn);
    render(<SyncSettings />);
    expect(await screen.findByText("Роздає синхронізацію")).toBeTruthy();
    expect(screen.getByText(/10\.8\.0\.2:41837, 192\.168\.1\.20:41837/)).toBeTruthy();
    expect(screen.getByText(/4F9A 21C7 0BE3 58D2/)).toBeTruthy();
    await screen.findByText("Телефон");
    expect(screen.getAllByRole("button", { name: /Відкликати/ })).toHaveLength(1);
    // The client-side "Turn off sync" isn't shown here - only "Turn off hosting".
    expect(screen.queryByRole("button", { name: "Вимкнути синхронізацію" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: /Додати пристрій/ }));
    await waitFor(() => expect(api.hubPair).toHaveBeenCalledTimes(1));
    expect(api.syncPair).not.toHaveBeenCalled();
  });

  it("phone updates: APK is picked via a file dialog and passed to the core; cancelling does nothing", async () => {
    api.syncStatus.mockResolvedValue(sharing);
    api.hubStatus.mockResolvedValue(hubOn);
    render(<SyncSettings />);
    expect(await screen.findByText(/Оновлення для телефонів: не роздається/)).toBeTruthy();
    pickFile.mockResolvedValueOnce(null);
    fireEvent.click(screen.getByRole("button", { name: /Вибрати APK/ }));
    await waitFor(() => expect(pickFile).toHaveBeenCalledTimes(1));
    expect(pickFile.mock.calls[0][0]).toMatchObject({ multiple: false, filters: [{ extensions: ["apk"] }] });
    expect(api.hubAppPublish).not.toHaveBeenCalled();
    pickFile.mockResolvedValueOnce("/home/u/Workflowice_0.45.1_arm64.apk");
    fireEvent.click(screen.getByRole("button", { name: /Вибрати APK/ }));
    await waitFor(() => expect(api.hubAppPublish).toHaveBeenCalledWith("/home/u/Workflowice_0.45.1_arm64.apk"));
    await waitFor(() => expect(app.toast).toHaveBeenCalledWith(expect.stringContaining("0.45.1")));
  });

  it("phone updates: the published version is shown right away, 'Remove' stops serving it", async () => {
    api.syncStatus.mockResolvedValue(sharing);
    api.hubStatus.mockResolvedValue({ ...hubOn, app: { version: "0.45.1", versionCode: 45001, size: 22_700_000 } });
    render(<SyncSettings />);
    expect(await screen.findByText(/Оновлення для телефонів: 0\.45\.1/)).toBeTruthy();
    expect(screen.getByText(/21,6 МБ/)).toBeTruthy();
    expect(screen.getByRole("button", { name: /Вибрати інший APK/ })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Прибрати" }));
    await waitFor(() => expect(api.hubAppRemove).toHaveBeenCalledTimes(1));
  });

  it("an APK verification error (foreign app) is shown to the user", async () => {
    api.syncStatus.mockResolvedValue(sharing);
    api.hubStatus.mockResolvedValue(hubOn);
    const err = { code: "invalid", message: "Це APK іншої програми (com.example.other), а не Workflowice" };
    api.hubAppPublish.mockRejectedValueOnce(err);
    pickFile.mockResolvedValueOnce("/tmp/other.apk");
    render(<SyncSettings />);
    fireEvent.click(await screen.findByRole("button", { name: /Вибрати APK/ }));
    await waitFor(() => expect(app.fail).toHaveBeenCalledWith(err));
  });

  it("port changed by itself - prompt to scan the QR again", async () => {
    api.syncStatus.mockResolvedValue(sharing);
    api.hubStatus.mockResolvedValue({ ...hubOn, portChanged: { from: 41205, to: 41837 } });
    render(<SyncSettings />);
    expect(await screen.findByText("Порт змінився: 41205 → 41837")).toBeTruthy();
    expect(screen.getByText(/«Відсканувати QR ще раз»/)).toBeTruthy();
  });

  it("core error shown as text; 'Add device' unavailable while hosting isn't running", async () => {
    api.syncStatus.mockResolvedValue(sharing);
    api.hubStatus.mockResolvedValue({ ...hubOn, running: false, addresses: [], error: "Порт 41837 зайнятий" });
    render(<SyncSettings />);
    expect(await screen.findByText("Роздача не працює")).toBeTruthy();
    expect(screen.getByText("Порт 41837 зайнятий")).toBeTruthy();
    expect(screen.getByText(/Адрес локальної мережі не знайдено/)).toBeTruthy();
    expect((screen.getByRole("button", { name: /Додати пристрій/ }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("not started yet - explains when hosting works", async () => {
    api.syncStatus.mockResolvedValue(sharing);
    api.hubStatus.mockResolvedValue({ ...hubOn, running: false });
    render(<SyncSettings />);
    expect(await screen.findByText("Запускаю роздачу…")).toBeTruthy();
    expect(screen.getByText(/поки програма відкрита й профіль розблоковано/)).toBeTruthy();
  });

  it("reissue only after confirming that all devices must reconnect", async () => {
    api.syncStatus.mockResolvedValue(sharing);
    api.hubStatus.mockResolvedValue(hubOn);
    render(<SyncSettings />);
    fireEvent.click(await screen.findByRole("button", { name: /Перевипустити сертифікат/ }));
    expect(screen.getByText(/всі пристрої, крім цього ПК, буде відкликано/)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Скасувати" }));
    expect(api.hubReissue).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: /Перевипустити сертифікат/ }));
    const dialog = screen.getByRole("dialog");
    fireEvent.click([...dialog.querySelectorAll("button")].find((b) => b.textContent === "Перевипустити сертифікат")!);
    await waitFor(() => expect(api.hubReissue).toHaveBeenCalledTimes(1));
  });

  it("'Turn off hosting' offers to wipe the hosting data", async () => {
    api.syncStatus.mockResolvedValue(sharing);
    api.hubStatus.mockResolvedValue(hubOn);
    render(<SyncSettings />);
    fireEvent.click(await screen.findByRole("button", { name: "Вимкнути роздачу" }));
    fireEvent.click(screen.getByRole("checkbox", { name: /Стерти дані роздачі/ }));
    const dialog = screen.getByRole("dialog");
    fireEvent.click([...dialog.querySelectorAll("button")].find((b) => b.textContent === "Вимкнути роздачу")!);
    await waitFor(() => expect(api.hubDisable).toHaveBeenCalledWith(true));
  });

  it("extra address: error visible before submitting, a valid one is added, an extra one removed", async () => {
    api.syncStatus.mockResolvedValue(sharing);
    api.hubStatus.mockResolvedValue(hubOn);
    render(<SyncSettings />);
    const input = await screen.findByPlaceholderText("10.8.0.2");
    const add = screen.getByRole("button", { name: /^Додати$/ }) as HTMLButtonElement;
    fireEvent.change(input, { target: { value: "8.8.8.8" } });
    expect(screen.getByText(/Лише адреса локальної мережі чи тунелю/)).toBeTruthy();
    expect(add.disabled).toBe(true);
    fireEvent.change(input, { target: { value: "10.9.0.4:0" } });
    expect(screen.getByText(/Порт — число від 1 до 65535/)).toBeTruthy();
    fireEvent.change(input, { target: { value: "10.9.0.4" } });
    fireEvent.click(add);
    await waitFor(() => expect(api.hubSetAddresses).toHaveBeenCalledWith(["10.8.0.2", "10.9.0.4"]));
    fireEvent.click(screen.getByRole("button", { name: "Прибрати 10.8.0.2" }));
    await waitFor(() => expect(api.hubSetAddresses).toHaveBeenLastCalledWith([]));
  });

  it("a manual port is applied via the button, 'Auto' restores the automatic one", async () => {
    api.syncStatus.mockResolvedValue(sharing);
    api.hubStatus.mockResolvedValue(hubOn);
    const { unmount } = render(<SyncSettings />);
    fireEvent.click(await screen.findByRole("button", { name: "Вручну" }));
    fireEvent.change(screen.getByRole("spinbutton", { name: "Порт" }), { target: { value: "42000" } });
    fireEvent.click(screen.getByRole("button", { name: "Застосувати" }));
    await waitFor(() => expect(api.hubSetPort).toHaveBeenCalledWith(42000));
    unmount();
    api.hubStatus.mockResolvedValue({ ...hubOn, portManual: true });
    render(<SyncSettings />);
    fireEvent.click(await screen.findByRole("button", { name: "Авто" }));
    await waitFor(() => expect(api.hubSetPort).toHaveBeenCalledWith(null));
  });

  it("firewall active - allow and undo commands to copy; no firewall - no hint", async () => {
    api.syncStatus.mockResolvedValue(sharing);
    api.hubStatus.mockResolvedValue(hubOn);
    api.hubFirewall.mockResolvedValue({
      port: 41837,
      kind: "ufw",
      allow: "sudo ufw allow from 10.0.0.0/8 to any port 41837",
      undo: "sudo ufw delete allow from 10.0.0.0/8 to any port 41837",
    });
    const writeText = vi.fn(async () => {});
    Object.assign(navigator, { clipboard: { writeText } });
    const { unmount } = render(<SyncSettings />);
    expect(await screen.findByText("Firewall (ufw) може не пускати пристрої на порт 41837")).toBeTruthy();
    expect(screen.getByText("sudo ufw delete allow from 10.0.0.0/8 to any port 41837")).toBeTruthy();
    fireEvent.click(screen.getAllByRole("button", { name: /Копіювати/ })[0]);
    await waitFor(() => expect(writeText).toHaveBeenCalledWith("sudo ufw allow from 10.0.0.0/8 to any port 41837"));
    unmount();
    api.hubFirewall.mockResolvedValue({ port: 41837, kind: "none", allow: null, undo: null });
    render(<SyncSettings />);
    await screen.findByText("Роздає синхронізацію");
    await act(async () => {});
    expect(screen.queryByTestId("firewall-hint")).toBeNull();
  });
});

describe("Connected to a hosting desktop", () => {
  it("desktop unreachable shows 'PC unreachable' and why, not 'Server unreachable'", async () => {
    api.syncStatus.mockResolvedValue({
      ...on,
      state: "offline",
      source: "pc",
      server: "pc-3f9c2a1d.wf-direct",
      addresses: ["192.168.1.20:41837"],
    });
    render(<SyncSettings />);
    expect(await screen.findByText("ПК недоступний — спробую ще")).toBeTruthy();
    expect(screen.queryByText(/Сервер недоступний/)).toBeNull();
    expect(screen.getByText(/програму на ПК закрито, ПК спить/)).toBeTruthy();
    expect(screen.getByText(/ПК, що роздає синхронізацію \(192\.168\.1\.20:41837\)/)).toBeTruthy();
  });

  it("server unreachable shows 'Server unreachable' as before", async () => {
    api.syncStatus.mockResolvedValue({ ...on, state: "offline" });
    render(<SyncSettings />);
    expect(await screen.findByText("Сервер недоступний — спробую ще")).toBeTruthy();
  });

  it("turning off on a device connected to a desktop doesn't offer to wipe storage on the other desktop", async () => {
    api.syncStatus.mockResolvedValue({ ...on, source: "pc" });
    render(<SyncSettings />);
    fireEvent.click(await screen.findByRole("button", { name: "Вимкнути синхронізацію" }));
    expect(screen.queryByRole("checkbox")).toBeNull();
    const dialog = screen.getByRole("dialog");
    fireEvent.click([...dialog.querySelectorAll("button")].find((b) => b.textContent === "Вимкнути синхронізацію")!);
    await waitFor(() => expect(api.syncDisconnect).toHaveBeenCalledWith(false));
  });

  it("desktop unreachable - 'Why?' checks addresses and names the reason", async () => {
    api.syncStatus.mockResolvedValue({
      ...on,
      state: "offline",
      source: "pc",
      server: "pc-3f9c2a1d.wf-direct",
      addresses: ["192.168.1.20:41837", "10.8.0.2:443"],
    });
    render(<SyncSettings />);
    fireEvent.click(await screen.findByRole("button", { name: "Чому недоступний?" }));
    expect(await screen.findByText(/ПК у мережі, але не приймає підключення/)).toBeTruthy();
    expect(screen.queryByText(/програму на ПК закрито, ПК спить/)).toBeNull();
    const list = screen.getByTestId("pc-diagnosis");
    expect(list.textContent).toContain("192.168.1.20:41837 — не приймає підключення");
    expect(list.textContent).toContain("10.8.0.2:443 — не відповідає");
  });

  it("on the phone, the desktop's QR again refreshes connection addresses without a new device", async () => {
    platform.android = true;
    api.syncStatus.mockResolvedValue({ ...on, state: "offline", source: "pc", device: "Телефон" });
    cameraAnswers({ outcome: "scanned", text: "wfsync1p:new" });
    render(<SyncSettings />);
    fireEvent.click(await screen.findByRole("button", { name: "Відсканувати QR ще раз" }));
    await waitFor(() => expect(api.syncRescan).toHaveBeenCalledWith("wfsync1p:new", "Телефон"));
    await waitFor(() => expect(app.toast).toHaveBeenCalledWith("Адреси ПК оновлено"));
    expect(api.syncConnect).not.toHaveBeenCalled();
  });

  it("on the phone without camera access, scanning again turns into pasting the string", async () => {
    platform.android = true;
    api.syncStatus.mockResolvedValue({ ...on, state: "offline", source: "pc", device: "Телефон" });
    cameraAnswers({ outcome: "denied" });
    render(<SyncSettings />);
    fireEvent.click(await screen.findByRole("button", { name: "Відсканувати QR ще раз" }));
    const dialog = await screen.findByRole("dialog");
    expect(app.fail).toHaveBeenCalled();
    fireEvent.change(dialog.querySelector("textarea")!, { target: { value: "wfsync1p:typed" } });
    fireEvent.click(screen.getByRole("button", { name: /Оновити підключення/ }));
    await waitFor(() => expect(api.syncRescan).toHaveBeenCalledWith("wfsync1p:typed", "Телефон"));
  });

  it("on a desktop connected to another desktop, the same step is pasting a string", async () => {
    api.syncStatus.mockResolvedValue({ ...on, state: "offline", source: "pc" });
    render(<SyncSettings />);
    fireEvent.click(await screen.findByRole("button", { name: "Вставити рядок з ПК ще раз" }));
    const dialog = screen.getByRole("dialog");
    const apply = [...dialog.querySelectorAll("button")].find((b) => b.textContent?.includes("Оновити підключення"))!;
    expect(apply.hasAttribute("disabled")).toBe(true);
    fireEvent.change(dialog.querySelector("textarea")!, { target: { value: "wfsync1p:line" } });
    fireEvent.click(apply);
    await waitFor(() => expect(api.syncRescan).toHaveBeenCalledWith("wfsync1p:line", "ПК"));
  });

  it("server unreachable - no desktop buttons", async () => {
    api.syncStatus.mockResolvedValue({ ...on, state: "offline" });
    render(<SyncSettings />);
    await screen.findByText("Сервер недоступний — спробую ще");
    expect(screen.queryByRole("button", { name: "Чому недоступний?" })).toBeNull();
  });
});

describe("device name", () => {
  it("a changed name persists after switching to another tab and back", async () => {
    api.syncStatus.mockResolvedValue(off);
    const first = render(<SyncSettings />);
    const input = await screen.findByDisplayValue("my-pc");
    fireEvent.change(input, { target: { value: "Ноутбук на кухні" } });
    first.unmount();
    render(<SyncSettings />);
    expect(await screen.findByDisplayValue("Ноутбук на кухні")).toBeTruthy();
  });
});

describe("profile copy", () => {
  it("a disconnected copy is explained next to the connection; 'Got it' dismisses the explanation", async () => {
    api.syncStatus.mockResolvedValue({ ...off, copied: true });
    render(<SyncSettings />);
    const notice = await screen.findByTestId("sync-copied");
    expect(notice.textContent).toMatch(/Цю копію відключено від синхронізації/);
    expect(notice.textContent).toMatch(/Додати пристрій/);
    expect(screen.getByPlaceholderText("wfsync1:…")).toBeTruthy();
    api.syncStatus.mockResolvedValue(off);
    fireEvent.click(screen.getByRole("button", { name: "Зрозуміло" }));
    await waitFor(() => expect(api.syncCopiedDismiss).toHaveBeenCalled());
    await waitFor(() => expect(screen.queryByTestId("sync-copied")).toBeNull());
  });

  it("a regular profile shows no explanation", async () => {
    api.syncStatus.mockResolvedValue(on);
    render(<SyncSettings />);
    await screen.findByText(/Синхронізовано/);
    expect(screen.queryByTestId("sync-copied")).toBeNull();
  });
});
