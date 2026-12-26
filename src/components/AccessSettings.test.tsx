// "Settings → Access to Flow" and the chips in the top card: every state, and that only the shown request is answered.
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { RemoteDevice, RemoteHostState, RemoteLogRow, RemotePairing, RemoteRequest } from "../api/remote";
import { SETTINGS_TAB_KEY } from "../lib/flow";

const OFF: RemoteHostState = {
  on: false,
  running: false,
  error: null,
  port: null,
  usualPort: null,
  addresses: [],
  reached: false,
  pairing: null,
  devices: [],
  listFull: false,
};
const ON: RemoteHostState = {
  ...OFF,
  on: true,
  running: true,
  port: 47910,
  usualPort: 47910,
  addresses: ["192.168.1.24:47910"],
};
const REQUEST: RemoteRequest = {
  id: "r1",
  name: "Pixel",
  kind: "phone",
  words: ["melon", "bridge", "owl", "paper"],
  known: false,
};
const pairing = (p: Partial<RemotePairing> = {}): RemotePairing => ({
  svg: null,
  text: null,
  address: null,
  code: null,
  until: Date.now() + 581_000,
  request: null,
  ended: null,
  ...p,
});
const device = (p: Partial<RemoteDevice> = {}): RemoteDevice => ({
  id: 7,
  name: "Pixel",
  kind: "phone",
  level: "view",
  added: 1,
  lastSeen: null,
  revoked: null,
  connections: 0,
  ...p,
});

let core = OFF;
let log: RemoteLogRow[] = [];
type Firewall = Awaited<ReturnType<typeof import("../api/remote").remoteHost.firewall>>;
const FIREWALLD: Firewall = { kind: "firewalld", allow: "sudo allow 47910", undo: "sudo undo 47910" };
let firewall: Firewall = null;
let firewallCode: Firewall = null;
const calls = {
  switch: vi.fn<(on: boolean) => Promise<void>>(async () => {}),
  pair: vi.fn<(phone: boolean) => Promise<void>>(async () => {}),
  pairCancel: vi.fn(async () => {}),
  approve: vi.fn<(id: string, level: string) => Promise<void>>(async () => {}),
  refuse: vi.fn<(id: string) => Promise<void>>(async () => {}),
  setLevel: vi.fn<(id: number, level: string) => Promise<void>>(async () => {}),
  revoke: vi.fn<(id: number) => Promise<void>>(async () => {}),
  disconnectAll: vi.fn(async () => 1),
};
const state = vi.fn(async () => core);
vi.mock("../api/remote", () => ({
  REMOTE_HOST_CHANGED: "remote-host-changed",
  remoteHost: {
    ...calls,
    state,
    log: async () => log,
    firewall: async (code: boolean) => (code ? firewallCode : firewall),
  },
}));
const heard = new Set<() => void>();
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (_: string, f: () => void) => {
    heard.add(f);
    return () => heard.delete(f);
  },
}));
const phone = { android: false };
vi.mock("@tauri-apps/api/core", () => ({ isTauri: () => true, invoke: vi.fn(), convertFileSrc: (x: string) => x }));
vi.mock("../lib/platform", async (orig) => ({
  ...(await orig<typeof import("../lib/platform")>()),
  isAndroid: () => phone.android,
}));
const app = { fail: vi.fn(), toast: vi.fn(), setPage: vi.fn() };
vi.mock("../state/app", () => ({ useApp: () => app }));

const { AccessSettings } = await import("./AccessSettings");
const { AccessChips } = await import("./AccessChips");
const { ALLOW_AFTER_MS, SUSPECT_AFTER_MS } = await import("./AccessDialog");

/** The core's state changes, and it says so. */
const change = async (next: RemoteHostState) => {
  core = next;
  await act(async () => heard.forEach((f) => f()));
};
const openSync = vi.fn();
const show = async (s: RemoteHostState) => {
  core = s;
  render(<AccessSettings onOpenSync={openSync} />);
  await screen.findByText("Доступ до Flow з інших пристроїв");
};
const button = (name: string | RegExp) => screen.getByRole<HTMLButtonElement>("button", { name });
const click = async (name: string | RegExp) => act(async () => void fireEvent.click(button(name)));
const ready = () => waitFor(() => expect(button(/Слова збігаються/).disabled).toBe(false), { timeout: 3000 });
const asking = (r: Partial<RemoteRequest> = {}) => ({ ...ON, pairing: pairing({ request: { ...REQUEST, ...r } }) });

beforeEach(() => {
  vi.clearAllMocks();
  log = [];
  firewall = null;
  firewallCode = null;
  phone.android = false;
  sessionStorage.clear();
});
// The store lets go of the core a moment after the last component.
afterEach(async () => {
  cleanup();
  await new Promise((r) => setTimeout(r, 5));
});

describe("the firewall", () => {
  const hint = () => screen.queryByTestId<HTMLDetailsElement>("firewall-hint");
  it("nobody has ever got in: the command is there at once, with one to undo it", async () => {
    firewall = FIREWALLD;
    await show(ON);
    await waitFor(() => expect(hint()?.open).toBe(true));
    expect(screen.getByText("sudo allow 47910")).toBeTruthy();
    expect(screen.getByText("sudo undo 47910")).toBeTruthy();
    expect(screen.getByText(/firewalld.*47910/)).toBeTruthy();
  });
  it("a device has got in: folded, but still there for another network", async () => {
    firewall = FIREWALLD;
    await show({ ...ON, reached: true, devices: [device()] });
    await waitFor(() => expect(hint()).toBeTruthy());
    expect(hint()!.open).toBe(false);
  });
  it("no firewall, or an unknown one: nothing to run", async () => {
    await show(ON);
    expect(hint()).toBeNull();
    cleanup();
    firewall = { kind: "unknown" };
    await show(ON);
    expect(hint()).toBeNull();
  });
  it("access turned off: only the command that closes the port again is left", async () => {
    firewall = FIREWALLD;
    await show(ON);
    await waitFor(() => expect(hint()).toBeTruthy());
    await change({ ...OFF, usualPort: 47910 });
    expect(hint()).toBeNull();
    expect(screen.getByTestId("firewall-undo")).toBeTruthy();
    expect(screen.getByText("sudo undo 47910")).toBeTruthy();
    expect(screen.queryByText("sudo allow 47910")).toBeNull();
  });
  it("access was never on: nothing to undo", async () => {
    firewall = FIREWALLD;
    await show(OFF);
    expect(screen.queryByTestId("firewall-undo")).toBeNull();
  });
  it("the usual port is taken: says so, and the command stays about the usual one", async () => {
    firewall = FIREWALLD;
    await show({ ...ON, port: 50001 });
    await waitFor(() => expect(hint()).toBeTruthy());
    expect(screen.getByText(/47910.*50001/)).toBeTruthy();
    expect(screen.getByText(/firewalld.*47910/)).toBeTruthy();
  });
  it("a code that no device answers unfolds the command by itself, with what a code needs", async () => {
    firewall = FIREWALLD;
    firewallCode = { ...FIREWALLD, allow: "sudo allow 47910 both" };
    await show({ ...ON, reached: true, pairing: pairing({ code: "AAAA", address: "192.168.1.24:47910" }) });
    vi.useFakeTimers();
    try {
      await click("Показати");
      const inside = () => within(screen.getByRole("dialog")).getByTestId<HTMLDetailsElement>("firewall-hint");
      expect(inside().open).toBe(false);
      await act(async () => void vi.advanceTimersByTime(SUSPECT_AFTER_MS));
      expect(inside().open).toBe(true);
      expect(within(inside()).getByText("sudo allow 47910 both")).toBeTruthy();
    } finally {
      vi.useRealTimers();
    }
  });
});

describe("the switch", () => {
  it("off: says nobody can connect and shows neither devices nor the log", async () => {
    await show(OFF);
    expect(screen.getByText(/під'єднатися до нього не можна/)).toBeTruthy();
    expect(screen.queryByText("Пристрої")).toBeNull();
    expect(screen.queryByText("Журнал підключень")).toBeNull();
    await act(async () => void fireEvent.click(screen.getByRole("checkbox")));
    expect(calls.switch).toHaveBeenCalledWith(true);
  });
  it("on: says where it works and that a restart ends access until somebody signs in", async () => {
    await show(ON);
    expect(screen.getByText(/Працює лише в домашній мережі або через ваш VPN\. Після перезавантаження/)).toBeTruthy();
    expect(screen.getByText("Жодного пристрою ще не дозволено.")).toBeTruthy();
  });
  it("on but failed: the reason and what to do; a device can't be connected", async () => {
    await show({ ...ON, running: false, error: "port is taken" });
    expect(screen.getByText("port is taken")).toBeTruthy();
    expect(screen.getByText(/Вимкніть доступ і ввімкніть знову/)).toBeTruthy();
    expect(button("Підключити пристрій").disabled).toBe(true);
  });
  it("on but not started yet", async () => {
    await show({ ...ON, running: false });
    expect(screen.getByText(/ще не запущено/)).toBeTruthy();
  });
  it("without a network it says why nobody can connect", async () => {
    await show({ ...ON, addresses: [] });
    expect(screen.getByText(/зараз не в мережі/)).toBeTruthy();
  });
  it("a flooded list of revoked devices leads to sync", async () => {
    await show({ ...ON, listFull: true });
    await click("Відкрити «Синхронізацію»");
    expect(openSync).toHaveBeenCalled();
  });
});

describe("connecting a device", () => {
  it("opens a QR for a phone, and on request an address and a code for a computer", async () => {
    await show(ON);
    calls.pair.mockImplementation(async (phone) => {
      core = {
        ...ON,
        pairing: phone
          ? pairing({ svg: "<svg></svg>", text: "QR-TEXT" })
          : pairing({ address: "192.168.1.24:47910", code: "DEMO1-DEMO2" }),
      };
    });
    await click("Підключити пристрій");
    expect(calls.pair).toHaveBeenLastCalledWith(true);
    expect(await screen.findByRole("img", { name: /QR-код/ })).toBeTruthy();
    expect(screen.getByText(/^9:4\d$/)).toBeTruthy();
    await click("Підключити інший ПК без камери");
    expect(calls.pair).toHaveBeenLastCalledWith(false);
    expect(await screen.findByText("DEMO1-DEMO2")).toBeTruthy();
    expect(screen.getByText("192.168.1.24:47910")).toBeTruthy();
    await click("Скасувати");
    expect(calls.pairCancel).toHaveBeenCalled();
    expect(screen.queryByRole("dialog")).toBeNull();
  });
  it("the words take the place of the code when the device knocks, and Allow doesn't react at once", async () => {
    await show(ON);
    calls.pair.mockImplementation(async () => {
      core = { ...ON, pairing: pairing({ svg: "<svg></svg>" }) };
    });
    await click("Підключити пристрій");
    await change(asking());
    expect(screen.getByText("melon")).toBeTruthy();
    expect(button(/Слова збігаються/).disabled).toBe(true);
    expect(ALLOW_AFTER_MS).toBeGreaterThanOrEqual(500);
  });
  it.each([
    ["expired", /Час вийшов/],
    ["tooManyAttempts", /кілька разів ввели неправильно/],
    ["refused", /Ви відмовили/],
    ["gone", /більше не чекає на відповідь/],
    ["kindChanged", /був іншого типу/],
    ["revokedKey", /раніше відкликали/],
    ["failed", /Не вдалося підключити/],
  ] as const)("ended: %s has its own sentence, on the page and in the dialog", async (ended, text) => {
    await show({ ...ON, pairing: pairing({ ended }) });
    expect(screen.getByText(text)).toBeTruthy();
    await change(asking());
    await click("Дозволити…");
    await change({ ...ON, pairing: pairing({ ended }) });
    expect(within(screen.getByRole("dialog")).getByText(text)).toBeTruthy();
    expect(screen.queryByRole("button", { name: /Слова збігаються/ })).toBeNull();
  });
});

describe("a request", () => {
  it("“view only” is chosen beforehand, and Allow sends it with this request's id", async () => {
    await show(asking());
    await click("Дозволити…");
    expect(button(/Лише перегляд/).getAttribute("aria-pressed")).toBe("true");
    expect(screen.queryByText(/повний доступ до цього ПК/)).toBeNull();
    await ready();
    await click(/Слова збігаються/);
    expect(calls.approve).toHaveBeenCalledWith("r1", "view");
  });
  it("“control” warns about full access and is sent as chosen", async () => {
    await show(asking());
    await click("Дозволити…");
    await click(/^Керувати/);
    expect(screen.getByText(/повний доступ до цього ПК/)).toBeTruthy();
    expect(screen.getByText(/запущені без запитів дозволу/)).toBeTruthy();
    await ready();
    await click(/Слова збігаються/);
    expect(calls.approve).toHaveBeenCalledWith("r1", "control");
  });
  it("is over when the device is in: the dialog closes and says so", async () => {
    await show(asking());
    await click("Дозволити…");
    await ready();
    await click(/Слова збігаються/);
    expect(button("Дозволяю…").disabled).toBe(true);
    await change({ ...ON, devices: [device()] });
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(app.toast).toHaveBeenCalledTimes(1);
  });
  it("an error of Allow is shown and the answer can be given again", async () => {
    calls.approve.mockRejectedValueOnce(new Error("no"));
    await show(asking());
    await click("Дозволити…");
    await ready();
    await click(/Слова збігаються/);
    expect(app.fail).toHaveBeenCalled();
    expect(button(/Слова збігаються/).disabled).toBe(false);
  });
  it("another request can't be allowed in the dialog of the first one", async () => {
    await show(asking());
    await click("Дозволити…");
    await ready();
    await change(asking({ id: "r2", name: "Stranger", words: ["a", "b", "c", "d"] }));
    const dialog = screen.getByRole("dialog");
    expect(within(dialog).queryByRole("button", { name: /Слова збігаються/ })).toBeNull();
    expect(within(dialog).queryByText(/Stranger/)).toBeNull();
    expect(calls.approve).not.toHaveBeenCalled();
    await act(async () => void fireEvent.click(within(dialog).getAllByRole("button", { name: "Закрити" })[1]));
    await click("Дозволити…");
    await ready();
    await click(/Слова збігаються/);
    expect(calls.approve.mock.calls).toEqual([["r2", "view"]]);
  });
  it("Refuse works from the list and from the dialog", async () => {
    await show(asking());
    await click("Відмовити");
    await click("Дозволити…");
    await act(
      async () => void fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Відмовити" })),
    );
    expect(calls.refuse.mock.calls).toEqual([["r1"], ["r1"]]);
    expect(screen.queryByRole("dialog")).toBeNull();
  });
  it("a computer: says it doesn't confirm presence; a known device: says its access is replaced", async () => {
    await show(asking({ kind: "computer", known: true }));
    await click("Дозволити…");
    const dialog = within(screen.getByRole("dialog"));
    expect(dialog.getByText("Комп'ютер")).toBeTruthy();
    expect(dialog.getByText(/не підтверджує присутність відбитком/)).toBeTruthy();
    expect(dialog.getByText(/Новий дозвіл замінить теперішній/)).toBeTruthy();
  });
  it("a new code can't be opened while a device waits: that would drop it", async () => {
    await show(asking());
    expect(button("Підключити пристрій").disabled).toBe(true);
  });
});

describe("devices and the log", () => {
  it("shows level, connections and last visit; revoked devices are not listed", async () => {
    await show({
      ...ON,
      devices: [
        device({ connections: 2, level: "control" }),
        device({ id: 8, name: "studio", kind: "computer" }),
        device({ id: 9, name: "old", revoked: 5 }),
      ],
    });
    expect(screen.getByText("підключено · з'єднань: 2")).toBeTruthy();
    expect(within(screen.getByRole("group", { name: "studio" })).getByText("ще не підключався")).toBeTruthy();
    expect(screen.queryByText("old")).toBeNull();
  });
  it("a level changes only after Done, with the warning seen before", async () => {
    await show({ ...ON, devices: [device()] });
    await click("Змінити рівень");
    await click(/^Керувати/);
    expect(screen.getByText(/повний доступ до цього ПК/)).toBeTruthy();
    expect(calls.setLevel).not.toHaveBeenCalled();
    await click("Готово");
    expect(calls.setLevel).toHaveBeenCalledWith(7, "control");
  });
  it("Revoke asks first and advises to revoke a stolen device in sync too", async () => {
    await show({ ...ON, devices: [device()] });
    await click("Відкликати");
    expect(screen.getByText(/відкличте його ще й у розділі «Синхронізація»/)).toBeTruthy();
    expect(calls.revoke).not.toHaveBeenCalled();
    await click("Відкликати");
    expect(calls.revoke).toHaveBeenCalledWith(7);
  });
  it("the log names this PC, repeats and long lists", async () => {
    log = [
      { at: 1, device: null, name: "", what: "on", count: 1 },
      ...Array.from({ length: 24 }, (_, i) => ({
        at: 1,
        device: 7,
        name: "Pixel",
        what: "read" as const,
        count: i + 2,
      })),
    ];
    await show(ON);
    expect(await screen.findByText("Цей ПК")).toBeTruthy();
    expect(screen.getAllByText("Pixel")).toHaveLength(19);
    await click("Показати всі (25)");
    expect(screen.getAllByText("Pixel")).toHaveLength(24);
  });
});

describe("the chips in the top card", () => {
  const chips = async (s: RemoteHostState) => {
    core = s;
    render(<AccessChips />);
    await act(async () => {});
  };
  it("nothing to say: no chips", async () => {
    await chips({ ...ON, devices: [device()] });
    expect(screen.queryByRole("button")).toBeNull();
  });
  it("a request appears by itself and leads to the section", async () => {
    await chips(ON);
    await change(asking());
    await click("Запит на доступ: 1");
    expect(sessionStorage.getItem(SETTINGS_TAB_KEY)).toBe("access");
    expect(app.setPage).toHaveBeenCalledWith("settings");
  });
  it("connected devices are named, and all can be disconnected", async () => {
    await chips({ ...ON, devices: [device({ connections: 1, level: "control" })] });
    await click(/Підключено:.*Pixel/);
    expect(screen.getByText(/Pixel.*керує цим ПК/)).toBeTruthy();
    await click("Відключити всіх");
    expect(calls.disconnectAll).toHaveBeenCalled();
  });
  it("a phone asks the core nothing", async () => {
    phone.android = true;
    await chips(asking());
    expect(state).not.toHaveBeenCalled();
  });
  it("several components share one listener and one answer", async () => {
    core = asking();
    render(
      <>
        <AccessChips />
        <AccessSettings onOpenSync={openSync} />
      </>,
    );
    await screen.findByText("Запит на доступ: 1");
    expect(heard.size).toBe(1);
  });
});
