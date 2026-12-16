import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const meta = { id: "p1", name: "Олена", login: "olena", color: "#888" };
const setMe = vi.fn();
vi.mock("../state/app", () => ({
  useApp: () => ({ profiles: { profiles: [meta], lastProfile: "p1", unlocked: null }, setMe }),
}));
const api = { unlock: vi.fn(async () => meta), recover: vi.fn(async () => meta) };
vi.mock("../api", () => ({
  api,
  errorCode: (e: { code?: string }) => e?.code ?? null,
  errorMessage: (e: unknown) => String(e),
}));
vi.mock("../components/AppLogo", () => ({ AppLogo: () => null }));
const fpState = { on: false, offer: false };
const fp = {
  fingerprintOn: vi.fn(() => fpState.on),
  shouldOfferFingerprint: vi.fn(async () => fpState.offer),
  enableFingerprint: vi.fn(async () => true),
  declineFingerprint: vi.fn(),
  forgetFingerprint: vi.fn(),
  passwordByFingerprint: vi.fn<() => Promise<string | null>>(async () => "pass-from-keystore"),
  FingerprintReset: class extends Error {},
};
vi.mock("../lib/fingerprint", () => fp);
const { Unlock } = await import("./Unlock");

const typePassword = (v: string) => {
  fireEvent.change(document.querySelector('input[type="password"]')!, { target: { value: v } });
  fireEvent.click(screen.getByRole("button", { name: "Увійти" }));
};

beforeEach(() => {
  vi.clearAllMocks();
  fpState.on = false;
  fpState.offer = false;
});

describe("Password length", () => {
  it("an old short password still signs in", async () => {
    render(<Unlock onNewProfile={() => {}} />);
    typePassword("old123");
    await waitFor(() => expect(api.unlock).toHaveBeenCalledWith("p1", "old123"));
  });

  it("a new password from the recovery form must be 10 characters, with our own explanation", async () => {
    const { container } = render(<Unlock onNewProfile={() => {}} />);
    fireEvent.click(screen.getByRole("button", { name: "Забули пароль?" }));
    const set = (sel: string, value: string) => fireEvent.change(container.querySelector(sel)!, { target: { value } });
    set('input[placeholder^="XXXX"]', "KEY");
    set('input[type="password"]', "nine char");
    fireEvent.submit(container.querySelector("form")!);
    expect(await screen.findByText(/закороткий/)).toBeTruthy();
    expect(api.recover).not.toHaveBeenCalled();
    set('input[type="password"]', "ten chars!");
    fireEvent.submit(container.querySelector("form")!);
    await waitFor(() => expect(api.recover).toHaveBeenCalledWith("p1", "KEY", "ten chars!"));
  });
});

describe("Profile login and fingerprint", () => {
  it("without fingerprints — a plain password login, no offers", async () => {
    render(<Unlock onNewProfile={() => {}} />);
    expect(screen.queryByRole("button", { name: /відбитком/ })).toBeNull();
    typePassword("p");
    await waitFor(() => expect(setMe).toHaveBeenCalledWith(meta));
    expect(fp.passwordByFingerprint).not.toHaveBeenCalled();
  });

  it('after a password login offers the fingerprint; "Yes" enables it with the same password and opens the profile', async () => {
    fpState.offer = true;
    render(<Unlock onNewProfile={() => {}} />);
    typePassword("typed-pass");
    fireEvent.click(await screen.findByRole("button", { name: /Так, входити відбитком/ }));
    await waitFor(() => expect(setMe).toHaveBeenCalledWith(meta));
    expect(fp.enableFingerprint).toHaveBeenCalledWith("p1", "typed-pass", expect.any(String));
  });

  it('"No, password only" remembers the refusal and opens the profile', async () => {
    fpState.offer = true;
    render(<Unlock onNewProfile={() => {}} />);
    typePassword("p");
    fireEvent.click(await screen.findByRole("button", { name: /Ні, лише паролем/ }));
    expect(fp.declineFingerprint).toHaveBeenCalledWith("p1");
    expect(setMe).toHaveBeenCalledWith(meta);
  });

  it("fingerprint enabled — prompt right away, the profile opens with the password from Keystore", async () => {
    fpState.on = true;
    render(<Unlock onNewProfile={() => {}} />);
    await waitFor(() => expect(api.unlock).toHaveBeenCalledWith("p1", "pass-from-keystore"));
    expect(setMe).toHaveBeenCalledWith(meta);
    expect(fp.passwordByFingerprint).toHaveBeenCalledTimes(1);
  });

  it("fingerprint cancelled — password login remains plus the fingerprint login button", async () => {
    fpState.on = true;
    fp.passwordByFingerprint.mockResolvedValueOnce(null);
    render(<Unlock onNewProfile={() => {}} />);
    expect(await screen.findByRole("button", { name: /Увійти відбитком/ })).toBeTruthy();
    await waitFor(() => expect(fp.passwordByFingerprint).toHaveBeenCalled());
    expect(api.unlock).not.toHaveBeenCalled();
  });

  it("the stored password is stale — fingerprint login is disabled with an explanation", async () => {
    fpState.on = true;
    api.unlock.mockRejectedValueOnce({ code: "wrong_secret" });
    render(<Unlock onNewProfile={() => {}} />);
    expect(await screen.findByText(/Пароль профілю змінено/)).toBeTruthy();
    expect(fp.forgetFingerprint).toHaveBeenCalledWith("p1");
    expect(setMe).not.toHaveBeenCalled();
  });

  it("the phone's fingerprints changed — an explanation, password login", async () => {
    fpState.on = true;
    fp.passwordByFingerprint.mockRejectedValueOnce(new fp.FingerprintReset());
    render(<Unlock onNewProfile={() => {}} />);
    expect(await screen.findByText(/Відбитки на телефоні змінились/)).toBeTruthy();
  });
});
