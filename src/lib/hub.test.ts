import { describe, expect, it } from "vitest";
import { checkHubAddress, firewallShown, hubState } from "./hub";

describe("hosting state", () => {
  it("an error outranks a port change, and a port change outranks normal operation", () => {
    expect(hubState({ running: false, error: "Порт 41837 зайнятий", portChanged: { from: 1, to: 2 } })).toBe("error");
    expect(hubState({ running: true, error: null, portChanged: { from: 41205, to: 41837 } })).toBe("portChanged");
    expect(hubState({ running: true, error: null, portChanged: null })).toBe("running");
    expect(hubState({ running: false, error: null, portChanged: null })).toBe("starting");
  });
});

describe("manual address", () => {
  it("accepts LAN and tunnel IPv4 addresses, with or without the node port", () => {
    expect(checkHubAddress(" 10.8.0.2 ", 41837, [])).toEqual({ ok: true, ip: "10.8.0.2" });
    expect(checkHubAddress("100.101.5.7:41837", 41837, [])).toEqual({ ok: true, ip: "100.101.5.7" });
    expect(checkHubAddress("172.20.1.1", 41837, [])).toMatchObject({ ok: true });
    expect(checkHubAddress("192.168.0.9", null, [])).toMatchObject({ ok: true });
  });
  it("a different port is an external forwarding or tunnel port and is stored with the address", () => {
    expect(checkHubAddress("10.8.0.2:443", 41837, [])).toEqual({ ok: true, ip: "10.8.0.2:443" });
    expect(checkHubAddress("10.8.0.2:443", 41837, ["10.8.0.2"])).toEqual({ ok: true, ip: "10.8.0.2:443" });
    expect(checkHubAddress("10.8.0.2:443", 41837, ["10.8.0.2:443"])).toEqual({ ok: false, error: "dup" });
    for (const s of ["10.8.0.2:0", "10.8.0.2:70000"])
      expect(checkHubAddress(s, 41837, [])).toEqual({ ok: false, error: "port" });
  });
  it("non-address, public, loopback, duplicate and a ninth entry are rejected with a reason", () => {
    for (const s of ["pc.example", "10.8.0", "300.1.1.1", "0.0.0.0", "224.0.0.1", "::1", "fd00::1"])
      expect(checkHubAddress(s, 41837, [])).toEqual({ ok: false, error: "bad" });
    expect(checkHubAddress("8.8.8.8", 41837, [])).toEqual({ ok: false, error: "public" });
    expect(checkHubAddress("172.32.0.1", 41837, [])).toEqual({ ok: false, error: "public" });
    expect(checkHubAddress("127.0.0.1", 41837, [])).toEqual({ ok: false, error: "loopback" });
    expect(checkHubAddress("10.8.0.2", 41837, ["10.8.0.2"])).toEqual({ ok: false, error: "dup" });
    const eight = Array.from({ length: 8 }, (_, i) => `10.0.0.${i + 1}`);
    expect(checkHubAddress("10.0.0.99", 41837, eight)).toEqual({ ok: false, error: "many" });
  });
});

describe("firewall hint", () => {
  it("only when the firewall is active or unknown and the port is known", () => {
    expect(firewallShown(null)).toBe(false);
    expect(firewallShown({ port: 41837, kind: "none", allow: null, undo: null })).toBe(false);
    expect(firewallShown({ port: null })).toBe(false);
    expect(firewallShown({ port: 41837, kind: "ufw", allow: "sudo ufw allow …", undo: "sudo ufw delete …" })).toBe(
      true,
    );
    expect(firewallShown({ port: 41837, kind: "unknown", allow: null, undo: null })).toBe(true);
  });
});
