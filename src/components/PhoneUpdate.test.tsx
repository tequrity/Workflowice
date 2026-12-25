import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { SNAPSHOT_KEY } from "../lib/snapshot";

const app = { toast: vi.fn() };
vi.mock("../state/app", () => ({ useApp: () => app }));
const events: { progress: (payload: unknown) => void } = { progress: () => {} };
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (_: string, f: (e: unknown) => void) => {
    events.progress = (payload) => f({ payload });
    return () => {};
  }),
}));
const FILE = { path: "/cache/open/update/a.apk", mime: "application/vnd.android.package-archive" };
const api = {
  appUpdateDownload: vi.fn(async () => FILE),
  setSetting: vi.fn<(key: string, value: unknown) => Promise<void>>(async () => {}),
};
const SAVED = { at: "saved", name: "Workflowice-update.apk" };
const saveUpdateOnPhone = vi.fn((): { at: string; name?: string } => SAVED);
vi.mock("../api", () => ({ api, saveUpdateOnPhone, errorMessage: (e: Error) => e.message }));

type Answer = Parameters<NonNullable<Window["__wfUpdate"]>>[0];
const say = (a: Answer) => window.__wfUpdate!(a);
const phone = {
  allowed: vi.fn(() => true),
  askAllowed: vi.fn(() => say({ state: "allowed" })),
  askNotifications: vi.fn(() => say({ state: "asked" })),
  prepare: vi.fn<(path: string) => void>(() => say({ state: "prepared" })),
  // By default Android replaces the app: no answer ever comes.
  commit: vi.fn<(title: string, text: string, group: string) => void>(() => {}),
  cancel: vi.fn(),
};

// A fresh module for every test: a downloaded file is remembered in it.
let PhoneUpdate: typeof import("./PhoneUpdate").PhoneUpdate;
beforeEach(async () => {
  vi.resetAllMocks();
  localStorage.clear();
  api.appUpdateDownload.mockResolvedValue(FILE);
  api.setSetting.mockResolvedValue(undefined);
  saveUpdateOnPhone.mockReturnValue(SAVED);
  phone.allowed.mockReturnValue(true);
  phone.askAllowed.mockImplementation(() => say({ state: "allowed" }));
  phone.askNotifications.mockImplementation(() => say({ state: "asked" }));
  phone.prepare.mockImplementation(() => say({ state: "prepared" }));
  window.WfUpdate = phone;
  vi.resetModules();
  ({ PhoneUpdate } = await import("./PhoneUpdate"));
});
afterEach(() => {
  delete window.WfUpdate;
  delete window.__wfUpdate;
});
const press = async (name: RegExp | string) => fireEvent.click(await screen.findByRole("button", { name }));
const update = () => press(/Завантажити й оновити/);
const open = () => render(<PhoneUpdate version="0.65.0" />);
/** The snapshot module the component uses after resetModules. */
const live = () => import("../lib/snapshot");

describe("installing", () => {
  it("nothing is downloaded or installed until the user presses the button", async () => {
    open();
    await act(async () => {});
    expect(api.appUpdateDownload).not.toHaveBeenCalled();
    expect(phone.prepare).not.toHaveBeenCalled();
  });

  it("downloads, checks, saves the drafts last, then hands the update to Android behind a dialog", async () => {
    (await live()).remember("chatDraft", "недописане");
    open();
    await update();
    await waitFor(() => expect(phone.commit).toHaveBeenCalled());
    expect(phone.prepare).toHaveBeenCalledWith(FILE.path);
    expect(phone.commit).toHaveBeenCalledWith(
      "Workflowice оновлено до 0.65.0",
      "Торкніться, щоб відкрити",
      "Оновлення",
    );
    expect(api.setSetting).toHaveBeenLastCalledWith(SNAPSHOT_KEY, { chatDraft: "недописане", settingsOpen: true });
    expect(phone.prepare.mock.invocationCallOrder[0]).toBeLessThan(api.setSetting.mock.invocationCallOrder[0]);
    expect(api.setSetting.mock.invocationCallOrder[0]).toBeLessThan(phone.commit.mock.invocationCallOrder[0]);
    expect(screen.getByRole("dialog")).toBeTruthy();
    expect(screen.getByText(/Програма зараз закриється/)).toBeTruthy();
  });

  it("shows the progress of the download and of the preparation", async () => {
    let done: (file: typeof FILE) => void = () => {};
    api.appUpdateDownload.mockReturnValue(new Promise((r) => (done = r)));
    phone.prepare.mockImplementation(() => say({ state: "preparing", done: 1048576, total: 4 * 1048576 }));
    open();
    await update();
    act(() => events.progress({ done: 2 * 1048576, total: 4 * 1048576 }));
    expect(screen.getByText("Завантажено 2.0 з 4.0 МБ")).toBeTruthy();
    await act(async () => done(FILE));
    expect(await screen.findByText("Готую до встановлення: 1.0 з 4.0 МБ")).toBeTruthy();
  });

  it("without a saved snapshot the update doesn't start: drafts would be lost", async () => {
    api.setSetting.mockRejectedValue(new Error("диск повний"));
    open();
    await update();
    expect((await screen.findByRole("alert")).textContent).toBe("диск повний");
    expect(phone.commit).not.toHaveBeenCalled();
    expect(phone.cancel).toHaveBeenCalled();
  });

  it("if the user left the page during the download, it waits and installs on return without downloading again", async () => {
    let done: (file: typeof FILE) => void = () => {};
    api.appUpdateDownload.mockReturnValue(new Promise((r) => (done = r)));
    const page = open();
    await update();
    page.unmount();
    await act(async () => done(FILE));
    await waitFor(() => expect(app.toast).toHaveBeenCalledWith(expect.stringMatching(/Оновлення завантажено/)));
    expect(phone.prepare).not.toHaveBeenCalled();
    open();
    await update();
    await waitFor(() => expect(phone.commit).toHaveBeenCalled());
    expect(api.appUpdateDownload).toHaveBeenCalledTimes(1);
  });

  it("if the user left while the file was being prepared, nothing is installed", async () => {
    phone.prepare.mockImplementation(() => {});
    const page = open();
    await update();
    await waitFor(() => expect(phone.prepare).toHaveBeenCalled());
    page.unmount();
    await act(async () => say({ state: "prepared" }));
    expect(phone.cancel).toHaveBeenCalled();
    expect(phone.commit).not.toHaveBeenCalled();
  });

  it("in the background it waits until the app is on screen", async () => {
    const seen = vi.spyOn(document, "visibilityState", "get").mockReturnValue("hidden");
    open();
    await update();
    await act(async () => {});
    expect(phone.prepare).not.toHaveBeenCalled();
    seen.mockReturnValue("visible");
    document.dispatchEvent(new Event("visibilitychange"));
    await waitFor(() => expect(phone.commit).toHaveBeenCalled());
    seen.mockRestore();
  });

  it("a file deleted with the closed profile is downloaded again", async () => {
    phone.prepare.mockImplementationOnce(() => say({ state: "gone" }));
    open();
    await update();
    await waitFor(() => expect(phone.commit).toHaveBeenCalled());
    expect(api.appUpdateDownload).toHaveBeenCalledTimes(2);
  });

  it("the notification question comes once, before the first update", async () => {
    const page = open();
    await update();
    await waitFor(() => expect(phone.commit).toHaveBeenCalledTimes(1));
    page.unmount();
    open();
    await update();
    await waitFor(() => expect(phone.commit).toHaveBeenCalledTimes(2));
    expect(phone.askNotifications).toHaveBeenCalledTimes(1);
  });
});

describe("Android's answers", () => {
  it("its own window: asks to confirm there; a refusal offers another try and the file", async () => {
    phone.commit.mockImplementation(() => say({ state: "confirm" }));
    open();
    await update();
    expect(await screen.findByText(/Підтвердьте оновлення у вікні Android/)).toBeTruthy();
    expect(screen.queryByRole("dialog")).toBeNull();
    await act(async () => say({ state: "cancelled" }));
    expect(screen.getByText(/Оновлення не встановлено/)).toBeTruthy();
    expect(saveUpdateOnPhone).not.toHaveBeenCalled();
    expect(api.setSetting).toHaveBeenLastCalledWith(SNAPSHOT_KEY, null);
    await press(/Зберегти файл/);
    expect((await screen.findByText(/Workflowice-update\.apk/)).getAttribute("role")).toBe("status");
    expect(api.appUpdateDownload).toHaveBeenCalledTimes(1);
  });

  it.each(["commit", "prepare"] as const)(
    "a failure in %s falls back to Downloads and names the reason",
    async (at) => {
      phone[at].mockImplementation(() => say({ state: "failed", reason: "INSTALL_FAILED_VERIFICATION_FAILURE" }));
      open();
      await update();
      expect((await screen.findByRole("alert")).textContent).toMatch(/не встановив оновлення.*VERIFICATION_FAILURE/);
      expect(saveUpdateOnPhone).toHaveBeenCalledWith(FILE);
      expect(screen.getByText(/Workflowice-update\.apk/)).toBeTruthy();
    },
  );

  it("Android 9 has no Downloads to write to: says to save the shared file", async () => {
    saveUpdateOnPhone.mockReturnValue({ at: "shared" });
    phone.commit.mockImplementation(() => say({ state: "failed" }));
    open();
    await update();
    expect(await screen.findByText(/Збережіть файл через вікно Android/)).toBeTruthy();
    expect(screen.queryByText(/Workflowice-update\.apk/)).toBeNull();
  });

  it("a foreign or older file is neither installed nor handed over", async () => {
    phone.prepare.mockImplementation(() => say({ state: "refused" }));
    open();
    await update();
    expect((await screen.findByRole("alert")).textContent).toMatch(/підписаний іншим ключем/);
    expect(phone.commit).not.toHaveBeenCalled();
    expect(saveUpdateOnPhone).not.toHaveBeenCalled();
  });

  it("“Save the file” refuses a foreign file too and doesn't tell the person to tap it", async () => {
    saveUpdateOnPhone.mockReturnValue({ at: "refused" });
    phone.commit.mockImplementation(() => say({ state: "cancelled" }));
    open();
    await update();
    await press(/Зберегти файл/);
    expect((await screen.findByRole("alert")).textContent).toMatch(/підписаний іншим ключем/);
    expect(screen.queryByText(/Торкніться/)).toBeNull();
  });

  it("a download error (SHA-256 mismatch) is shown and the button works again", async () => {
    api.appUpdateDownload.mockRejectedValueOnce(new Error("не збігається"));
    open();
    await update();
    expect((await screen.findByRole("alert")).textContent).toBe("не збігається");
    await update();
    await waitFor(() => expect(phone.commit).toHaveBeenCalled());
  });
});

describe("“Install unknown apps” is off", () => {
  beforeEach(() => phone.allowed.mockReturnValue(false));

  it("explains before opening Android's screen and continues on return", async () => {
    open();
    await update();
    expect(screen.getByText(/Дозволити з цього джерела/)).toBeTruthy();
    expect(phone.askAllowed).not.toHaveBeenCalled();
    expect(api.appUpdateDownload).not.toHaveBeenCalled();
    await press("Відкрити налаштування Android");
    await waitFor(() => expect(phone.commit).toHaveBeenCalled());
  });

  it("still off on return: says so and offers the file", async () => {
    phone.askAllowed.mockImplementation(() => say({ state: "denied" }));
    open();
    await update();
    await press("Відкрити налаштування Android");
    expect((await screen.findByRole("alert")).textContent).toMatch(/Дозволу ще немає/);
    expect(phone.prepare).not.toHaveBeenCalled();
    await press(/Зберегти файл/);
    await waitFor(() => expect(saveUpdateOnPhone).toHaveBeenCalledWith(FILE));
    expect(phone.commit).not.toHaveBeenCalled();
  });

  it("Android closed the app when the switch was turned on: the way back is in the snapshot", async () => {
    phone.askAllowed.mockImplementation(() => {});
    open();
    await update();
    await press("Відкрити налаштування Android");
    await waitFor(() => expect(phone.askAllowed).toHaveBeenCalled());
    const saved = api.setSetting.mock.calls.at(-1)![1] as { updateResume: { version: string } };
    expect(saved.updateResume.version).toBe("0.65.0");
  });

  it.each([
    ["the same version, just now", "0.65.0", 0, true],
    ["another version", "0.64.9", 0, false],
    ["too long ago", "0.65.0", 11 * 60_000, false],
  ])("after the restart continues for %s: %s", async (_, version, ago, goes) => {
    phone.allowed.mockReturnValue(true);
    const s = await live();
    s.remember("updateResume", { version, at: Date.now() - (ago as number) });
    open();
    if (goes) await waitFor(() => expect(phone.commit).toHaveBeenCalled());
    else {
      await act(async () => {});
      expect(api.appUpdateDownload).not.toHaveBeenCalled();
    }
    expect(s.recall("updateResume")).toBeUndefined();
  });
});
