import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const app = { toast: vi.fn(), fail: vi.fn() };
vi.mock("../state/app", () => ({ useApp: () => app }));
const api = { checkPassword: vi.fn(async () => {}) };
vi.mock("../api", () => ({ api, errorCode: (e: { code?: string }) => e?.code ?? null }));
const st = { available: true, on: false };
const fp = {
  fingerprintAvailable: vi.fn(async () => st.available),
  fingerprintOn: vi.fn(() => st.on),
  enableFingerprint: vi.fn(async () => true),
  forgetFingerprint: vi.fn(),
};
vi.mock("../lib/fingerprint", () => fp);
const { FingerprintSetting } = await import("./FingerprintSetting");

beforeEach(() => {
  vi.clearAllMocks();
  st.available = true;
  st.on = false;
});

describe("Settings → Profile: fingerprint login", () => {
  it("on desktop or without fingerprints the section is absent", async () => {
    st.available = false;
    const { container } = render(<FingerprintSetting profileId="p1" />);
    await waitFor(() => expect(fp.fingerprintAvailable).toHaveBeenCalled());
    expect(container.textContent).toBe("");
  });

  it("enabling checks the password first, then the fingerprint", async () => {
    render(<FingerprintSetting profileId="p1" />);
    await screen.findByRole("button", { name: /Увімкнути вхід відбитком/ });
    fireEvent.change(document.querySelector('input[type="password"]')!, { target: { value: "right" } });
    fireEvent.click(await screen.findByRole("button", { name: /Увімкнути вхід відбитком/ }));
    await waitFor(() => expect(fp.enableFingerprint).toHaveBeenCalledWith("p1", "right", expect.any(String)));
    expect(api.checkPassword).toHaveBeenCalledWith("right");
    expect(await screen.findByRole("button", { name: /Вимкнути вхід відбитком/ })).toBeTruthy();
  });

  it("a wrong password is not encrypted under the fingerprint", async () => {
    api.checkPassword.mockRejectedValueOnce({ code: "wrong_secret" });
    render(<FingerprintSetting profileId="p1" />);
    await screen.findByRole("button", { name: /Увімкнути вхід відбитком/ });
    fireEvent.change(document.querySelector('input[type="password"]')!, { target: { value: "wrong" } });
    fireEvent.click(await screen.findByRole("button", { name: /Увімкнути вхід відбитком/ }));
    expect(await screen.findByText(/Неправильний пароль|невірний|не підходить/i)).toBeTruthy();
    expect(fp.enableFingerprint).not.toHaveBeenCalled();
  });

  it("disabling erases the stored data", async () => {
    st.on = true;
    render(<FingerprintSetting profileId="p1" />);
    fireEvent.click(await screen.findByRole("button", { name: /Вимкнути вхід відбитком/ }));
    expect(fp.forgetFingerprint).toHaveBeenCalledWith("p1");
  });
});
