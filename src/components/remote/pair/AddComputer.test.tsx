import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { PresenceState, RemoteComputer, RemoteOffer } from "../../../api/remote";
import { uk } from "../../../i18n/uk";

const remote = {
  presenceState: vi.fn<() => Promise<PresenceState>>(),
  pairQr: vi.fn<(text: string, name: string) => Promise<RemoteOffer>>(),
  pairCode: vi.fn<(address: string, code: string, name: string) => Promise<RemoteOffer>>(),
  pairConfirm: vi.fn<() => Promise<RemoteComputer>>(),
  pairCancel: vi.fn<() => Promise<void>>(),
  forget: vi.fn<(computer: string) => Promise<void>>(),
};
vi.mock("../../../api/remote", () => ({ remote }));
let phone = true;
vi.mock("../../../lib/platform", () => ({ isAndroid: () => phone }));
let allowed = true;
const ensure = vi.fn<(addresses: readonly string[]) => Promise<boolean>>();
vi.mock("../../LocalNetwork", () => ({
  useLocalNetwork: () => ({ ensure, dialog: null }),
  LocalNetworkNotice: ({ onGranted }: { onGranted: () => void }) => (
    <button onClick={onGranted}>мережу дозволено</button>
  ),
}));
const { AddComputer } = await import("./AddComputer");

const OFFER: RemoteOffer = { name: "Ноутбук", words: ["abandon", "zoo", "ride", "oven"] };
const PC: RemoteComputer = { id: "k1", name: "Ноутбук", level: "view", added: 1, lastSeen: 1 };
const onDone = vi.fn();
const onCancel = vi.fn();
const later = <T,>() => {
  let resolve!: (v: T) => void;
  let reject!: (e: unknown) => void;
  const promise = new Promise<T>((a, b) => ((resolve = a), (reject = b)));
  return { promise, resolve, reject };
};
const settle = () => act(async () => void (await new Promise((r) => setTimeout(r))));
const open = async () => {
  const r = render(<AddComputer dark={false} onDone={onDone} onCancel={onCancel} />);
  await settle();
  return r;
};
const button = (key: keyof typeof uk) => screen.getByRole("button", { name: uk[key] });
const press = async (key: keyof typeof uk) => {
  fireEvent.click(button(key));
  await settle();
};
const scanned = async (text = "WFREMOTE1:ABC") => {
  act(() => window.__wfScan!({ outcome: "scanned", text }));
  await settle();
};
const start = vi.fn();

beforeEach(() => {
  vi.resetAllMocks();
  phone = allowed = true;
  ensure.mockImplementation(async () => allowed);
  window.WfScan = { start };
  remote.presenceState.mockResolvedValue({ problem: null, code: true });
  remote.pairQr.mockResolvedValue(OFFER);
  remote.pairCode.mockResolvedValue(OFFER);
  remote.pairConfirm.mockResolvedValue(PC);
  remote.pairCancel.mockResolvedValue();
  remote.forget.mockResolvedValue();
});
afterEach(() => {
  delete window.__wfScan;
});

describe("adding a computer on the phone", () => {
  it("the camera, the words, the person's yes, the computer's yes", async () => {
    const paired = later<RemoteComputer>();
    remote.pairConfirm.mockReturnValue(paired.promise);
    await open();
    expect(start.mock.calls[0][0]).toContain(uk["pair.where"]);
    await scanned();
    expect(ensure).toHaveBeenCalled();
    expect(remote.pairQr).toHaveBeenCalledWith("WFREMOTE1:ABC", "");
    expect(screen.getAllByRole("listitem").map((li) => li.textContent!.slice(1))).toEqual(OFFER.words);
    expect(screen.getByRole("heading", { level: 1 }).textContent).toContain("Ноутбук");
    expect(remote.pairConfirm, "nothing is agreed before the person says so").not.toHaveBeenCalled();
    await press("pair.yes");
    expect(screen.getByRole("status").textContent).toBe(uk["pair.waiting"]);
    paired.resolve(PC);
    await settle();
    expect(screen.getByRole("status").textContent).toBe(uk["pair.allowed"]);
    expect(onDone).not.toHaveBeenCalled();
    await press("pair.open");
    expect(onDone).toHaveBeenCalledWith(PC);
    expect(remote.pairCancel).not.toHaveBeenCalled();
  });

  it("a phone without a screen lock learns it before the camera opens", async () => {
    remote.presenceState.mockResolvedValue({ problem: "noLock", code: true });
    await open();
    expect(start).not.toHaveBeenCalled();
    expect(screen.getByRole("alert").textContent).toBe(uk["pair.noLock"]);
    remote.presenceState.mockResolvedValue({ problem: null, code: true });
    await press("pair.retry");
    expect(start).toHaveBeenCalled();
  });

  it("words that differ end the attempt on both sides", async () => {
    await open();
    await scanned();
    await press("pair.differ");
    expect(remote.pairCancel).toHaveBeenCalled();
    expect(remote.pairConfirm).not.toHaveBeenCalled();
    expect(screen.getByRole("alert").textContent).toBe(uk["pair.cancelledWhy"]);
  });

  it("a computer that answered at the very moment of cancelling doesn't stay", async () => {
    const paired = later<RemoteComputer>();
    remote.pairConfirm.mockReturnValue(paired.promise);
    await open();
    await scanned();
    await press("pair.yes");
    await press("pair.differ");
    paired.resolve(PC);
    await settle();
    expect(remote.forget).toHaveBeenCalledWith("k1");
    expect(screen.queryByText(uk["pair.allowed"])).toBeNull();
  });

  it("Back cancels; an answer that comes after it is refused", async () => {
    const offered = later<RemoteOffer>();
    remote.pairQr.mockReturnValue(offered.promise);
    const { container, unmount } = await open();
    await scanned();
    fireEvent.click(container.querySelector("[data-back]")!);
    expect(onCancel).toHaveBeenCalled();
    unmount();
    expect(remote.pairCancel).not.toHaveBeenCalled();
    offered.resolve(OFFER);
    await settle();
    expect(remote.pairCancel).toHaveBeenCalledOnce();
  });

  it("closing the screen with the words on it cancels, too", async () => {
    const { unmount } = await open();
    await scanned();
    unmount();
    expect(remote.pairCancel).toHaveBeenCalled();
  });

  it("without the camera the address and the code can be typed", async () => {
    await open();
    act(() => window.__wfScan!({ outcome: "denied" }));
    await settle();
    expect(screen.getByRole("alert").textContent).toBe(uk["pair.camDenied"]);
    await press("pair.byHand");
    expect(button("pair.scan")).toBeTruthy();
  });

  it("without the local network nothing is sent; once allowed it goes on by itself", async () => {
    allowed = false;
    await open();
    await scanned();
    expect(remote.pairQr).not.toHaveBeenCalled();
    allowed = true;
    fireEvent.click(screen.getByText("мережу дозволено"));
    await settle();
    expect(remote.pairQr).toHaveBeenCalledWith("WFREMOTE1:ABC", "");
  });

  const errors: [string, keyof typeof uk | null][] = [
    ["remote_offline", "pair.helpOffline"],
    ["remote_pair_code", "pair.helpNew"],
    ["remote_pair_expired", "pair.helpNew"],
    ["remote_key", null],
  ];
  it.each(errors)("%s while connecting: what happened and what to do", async (code, help) => {
    remote.pairQr.mockRejectedValue({ code, message: "Що сталося. " });
    await open();
    await scanned();
    expect(screen.getByRole("alert").textContent).toBe("Що сталося. " + (help ? uk[help] : ""));
    await press("pair.retry");
    expect(start).toHaveBeenCalledTimes(2);
  });

  it.each(["remote_pair_declined", "remote_pair_again"])("%s instead of a yes: can begin again", async (code) => {
    remote.pairConfirm.mockRejectedValue({ code, message: "Ні" });
    await open();
    await scanned();
    await press("pair.yes");
    expect(screen.getByRole("alert").textContent).toContain("Ні");
    await press("pair.retry");
    expect(start).toHaveBeenCalledTimes(2);
  });
});

describe("adding a computer on a computer", () => {
  it("by an address and a code, without a camera or a key", async () => {
    phone = false;
    await open();
    expect(start).not.toHaveBeenCalled();
    expect(remote.presenceState).not.toHaveBeenCalled();
    expect(screen.queryByRole("button", { name: uk["pair.scan"] })).toBeNull();
    expect((button("pair.connect") as HTMLButtonElement).disabled).toBe(true);
    fireEvent.change(screen.getByLabelText(uk["pair.address"]), { target: { value: " 192.168.1.20:40000 " } });
    fireEvent.change(screen.getByLabelText(uk["pair.code"]), { target: { value: "ABCD-1234" } });
    await press("pair.connect");
    expect(remote.pairCode).toHaveBeenCalledWith("192.168.1.20:40000", "ABCD-1234", "");
    await press("pair.yes");
    await press("pair.open");
    expect(onDone).toHaveBeenCalledWith(PC);
  });

  it("a wrong code keeps what was typed", async () => {
    phone = false;
    remote.pairCode.mockRejectedValue({ code: "remote_pair_code", message: "Код не підходить" });
    await open();
    fireEvent.change(screen.getByLabelText(uk["pair.address"]), { target: { value: "192.168.1.20:40000" } });
    fireEvent.change(screen.getByLabelText(uk["pair.code"]), { target: { value: "X" } });
    await press("pair.connect");
    await press("pair.retry");
    expect((screen.getByLabelText(uk["pair.address"]) as HTMLInputElement).value).toBe("192.168.1.20:40000");
  });
});
