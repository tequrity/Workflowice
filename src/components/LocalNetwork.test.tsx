import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { SyncView } from "../api";

const api = { syncStatus: vi.fn<() => Promise<Partial<SyncView>>>(), syncNow: vi.fn(async () => {}) };
vi.mock("../api", () => ({ api }));
const { LocalNetworkGate, LocalNetworkNotice, LOCAL_NETWORK_ASKED } = await import("./LocalNetwork");

const net = { granted: false, answer: { granted: true, blocked: false } };
const ask = vi.fn(() => {
  net.granted = net.answer.granted;
  window.__wfLocalNetwork!(net.answer);
});
const openSettings = vi.fn();
const linked = (addresses: string[], direct?: SyncView["direct"]) =>
  api.syncStatus.mockResolvedValue({ connected: true, addresses, direct });

beforeEach(() => {
  vi.clearAllMocks();
  localStorage.clear();
  net.granted = false;
  net.answer = { granted: true, blocked: false };
  window.WfLocalNetwork = { granted: () => net.granted, ask, openSettings };
});
afterEach(() => delete window.WfLocalNetwork);
const settle = () => new Promise((r) => setTimeout(r, 20));

describe("a phone that already syncs with a private address", () => {
  it("explains first, then asks Android, then syncs", async () => {
    linked(["192.168.1.5:41837"]);
    render(<LocalNetworkGate />);
    await screen.findByText("Доступ до локальної мережі");
    expect(ask).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Далі" }));
    await waitFor(() => expect(api.syncNow).toHaveBeenCalled());
    expect(ask).toHaveBeenCalledTimes(1);
  });

  it("“Not now” leaves Android's question unasked and is remembered", async () => {
    linked(["192.168.1.5:41837"]);
    const first = render(<LocalNetworkGate />);
    fireEvent.click(await screen.findByRole("button", { name: "Не зараз" }));
    await waitFor(() => expect(localStorage.getItem(LOCAL_NETWORK_ASKED)).toBe("1"));
    first.unmount();
    render(<LocalNetworkGate />);
    await settle();
    expect(ask).not.toHaveBeenCalled();
    expect(api.syncStatus).toHaveBeenCalledTimes(1);
  });

  it("a private address of the direct path counts too, but only while the path is on", async () => {
    const direct = { state: "off" as const, relay: null, addresses: ["10.0.0.2:4000"] };
    linked(["203.0.113.7:443"], direct);
    const first = render(<LocalNetworkGate />);
    await settle();
    expect(screen.queryByText("Доступ до локальної мережі")).toBeNull();
    first.unmount();
    linked(["203.0.113.7:443"], { ...direct, state: "waiting" });
    render(<LocalNetworkGate />);
    await screen.findByText("Доступ до локальної мережі");
  });

  it("nothing is asked for a public server, without sync, or with the permission", async () => {
    linked(["203.0.113.7:443"]);
    render(<LocalNetworkGate />);
    await settle();
    api.syncStatus.mockResolvedValue({ connected: false, addresses: [] });
    render(<LocalNetworkGate />);
    await settle();
    net.granted = true;
    linked(["192.168.1.5:41837"]);
    render(<LocalNetworkGate />);
    await settle();
    expect(screen.queryByText("Доступ до локальної мережі")).toBeNull();
    expect(ask).not.toHaveBeenCalled();
  });
});

describe("after a refusal", () => {
  it("says what doesn't work and asks again on a tap", async () => {
    const onGranted = vi.fn();
    render(<LocalNetworkNotice onGranted={onGranted} />);
    expect(screen.getByText(/Усе інше працює/)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Дозволити доступ" }));
    await waitFor(() => expect(onGranted).toHaveBeenCalled());
  });

  it("when Android won't ask any more, leads to its settings and notices the change on return", async () => {
    net.answer = { granted: false, blocked: true };
    const onGranted = vi.fn();
    render(<LocalNetworkNotice onGranted={onGranted} />);
    fireEvent.click(screen.getByRole("button", { name: "Дозволити доступ" }));
    fireEvent.click(await screen.findByRole("button", { name: "Відкрити налаштування Android" }));
    expect(openSettings).toHaveBeenCalled();
    expect(screen.getByText(/Пристрої поблизу/)).toBeTruthy();
    expect(onGranted).not.toHaveBeenCalled();
    net.granted = true;
    document.dispatchEvent(new Event("visibilitychange"));
    expect(onGranted).toHaveBeenCalledTimes(1);
  });
});
