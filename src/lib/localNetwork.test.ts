import { afterEach, describe, expect, it, vi } from "vitest";
import { askLocalNetwork, isLocalAddress, localNetworkGranted, needsLocalNetwork } from "./localNetwork";

afterEach(() => {
  delete window.WfLocalNetwork;
  delete window.__wfLocalNetwork;
});
const phone = (granted: boolean, ask = vi.fn()) => {
  window.WfLocalNetwork = { granted: () => granted, ask, openSettings: vi.fn() };
  return ask;
};

describe("which addresses Android 17 treats as local", () => {
  it.each([
    "192.168.1.10:8443",
    "10.0.2.2",
    "172.16.0.1:443",
    "172.31.255.1",
    "169.254.3.4",
    "100.64.0.1:41837",
    "100.127.1.1",
    "[fd7a:115c::1]:443",
    "fe80::1",
    "[::ffff:192.168.1.2]:80",
    "nas.lan:443",
    "pc.local",
  ])("%s is local", (a) => expect(isLocalAddress(a)).toBe(true));

  it.each([
    "203.0.113.7:443",
    "172.32.0.1",
    "172.15.0.1",
    "100.63.0.1",
    "100.128.0.1",
    "192.169.0.1",
    "127.0.0.1:5000",
    "[2001:db8::1]:443",
    "sync.example.com:443",
    "10.example.com",
    "999.1.1.1",
    "",
  ])("“%s” is not", (a) => expect(isLocalAddress(a)).toBe(false));
});

describe("permission for the local network", () => {
  it("off Android everything is granted", () => {
    expect(localNetworkGranted()).toBe(true);
    expect(needsLocalNetwork(["192.168.1.1:1"])).toBe(false);
  });

  it("is needed only for a private address, and only while not granted", () => {
    phone(false);
    expect(needsLocalNetwork(["203.0.113.7:443", "192.168.1.1:443"])).toBe(true);
    expect(needsLocalNetwork(["203.0.113.7:443"])).toBe(false);
    expect(needsLocalNetwork([])).toBe(false);
    phone(true);
    expect(needsLocalNetwork(["192.168.1.1:443"])).toBe(false);
  });

  it("passes Android's answer on", async () => {
    phone(
      false,
      vi.fn(() => window.__wfLocalNetwork!({ granted: false, blocked: true })),
    );
    expect(await askLocalNetwork()).toEqual({ granted: false, blocked: true });
    expect(window.__wfLocalNetwork).toBeUndefined();
  });
});
