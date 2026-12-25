import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { PresenceEnd, PresenceState } from "../../../api/remote";
import { uk } from "../../../i18n/uk";

const remote = {
  presenceState: vi.fn<() => Promise<PresenceState>>(),
  presence: vi.fn<(computer: string) => Promise<PresenceEnd>>(),
};
vi.mock("../../../api/remote", () => ({ remote }));
const { ConfirmPresence } = await import("./ConfirmPresence");

const onConfirmed = vi.fn();
const onAddAgain = vi.fn();
const open = async () => {
  render(
    <ConfirmPresence computer={{ id: "pc", name: "Ноутбук" }} onConfirmed={onConfirmed} onAddAgain={onAddAgain} />,
  );
  await act(async () => {});
};
const button = (key: keyof typeof uk) => screen.queryByRole("button", { name: uk[key] });
const confirm = async () => {
  fireEvent.click(button("pair.confirm")!);
  await act(async () => {});
};

beforeEach(() => {
  vi.resetAllMocks();
  remote.presenceState.mockResolvedValue({ problem: null, code: true });
  remote.presence.mockResolvedValue("confirmed");
});

describe("the locked screen of a computer", () => {
  it("names the computer and asks only when the person presses the button", async () => {
    await open();
    expect(screen.getByRole("heading").textContent).toContain("Ноутбук");
    expect(remote.presence).not.toHaveBeenCalled();
    await confirm();
    expect(remote.presence).toHaveBeenCalledWith("pc");
    expect(onConfirmed).toHaveBeenCalledOnce();
  });

  it("says that only a fingerprint will do where the code won't", async () => {
    remote.presenceState.mockResolvedValue({ problem: null, code: false });
    await open();
    expect(screen.getByText(uk["pair.lockFinger"])).toBeTruthy();
    expect(screen.queryByText(uk["pair.lockText"])).toBeNull();
  });

  it("a person who changed their mind sees the same screen", async () => {
    remote.presence.mockResolvedValue("cancelled");
    await open();
    await confirm();
    expect(onConfirmed).not.toHaveBeenCalled();
    expect(screen.queryByRole("alert")).toBeNull();
    expect(button("pair.confirm")).toBeTruthy();
  });

  const told: [PresenceEnd, keyof typeof uk][] = [
    ["lockout", "pair.lockout"],
    ["lockoutLong", "pair.lockoutLong"],
    ["noLock", "pair.noLock"],
    ["noFingerprint", "pair.noFinger"],
    ["unsupported", "pair.unsupported"],
    ["interrupted", "pair.interrupted"],
    ["busy", "pair.busy"],
    ["failed", "pair.notConfirmed"],
  ];
  it.each(told)("%s: stays locked, says why, can be tried again", async (end, key) => {
    remote.presence.mockResolvedValue(end);
    await open();
    await confirm();
    expect(onConfirmed).not.toHaveBeenCalled();
    expect(screen.getByRole("alert").textContent).toBe(uk[key]);
    expect(button("pair.confirm")).toBeTruthy();
    expect(button("pair.add")).toBeNull();
  });

  it("a lost key leads to adding the computer again", async () => {
    remote.presence.mockResolvedValue("keyLost");
    await open();
    await confirm();
    expect(button("pair.confirm")).toBeNull();
    fireEvent.click(button("pair.add")!);
    expect(onAddAgain).toHaveBeenCalledOnce();
  });

  it("a confirmation the computer rejects can be tried again or the computer added anew", async () => {
    remote.presence.mockResolvedValue("rejected");
    await open();
    await confirm();
    expect(button("pair.confirm") && button("pair.add")).toBeTruthy();
  });

  it("a computer that doesn't answer is told apart from a refusal", async () => {
    remote.presence.mockRejectedValue({ code: "remote_offline", message: "Немає зв’язку" });
    await open();
    await confirm();
    expect(screen.getByRole("alert").textContent).toBe("Немає зв’язку" + uk["pair.helpOffline"]);
  });

  it("notices a screen lock added in Android settings", async () => {
    remote.presenceState.mockResolvedValue({ problem: "noLock", code: true });
    await open();
    expect(screen.getByRole("alert").textContent).toBe(uk["pair.noLock"]);
    remote.presenceState.mockResolvedValue({ problem: null, code: true });
    await act(async () => void document.dispatchEvent(new Event("visibilitychange")));
    expect(screen.queryByRole("alert")).toBeNull();
  });
});
