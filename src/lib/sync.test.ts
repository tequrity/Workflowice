import { describe, expect, it } from "vitest";
import { ago, diagnosisVerdict, linkKind, revsForTables, statusKey } from "./sync";

describe("sync in the UI", () => {
  it("a remote task change refreshes tasks, chat, marks and report", () => {
    expect(revsForTables(["tasks"]).sort()).toEqual(["marks", "messages", "report", "tasks"]);
  });

  it("an unknown table (from a newer version) breaks nothing", () => {
    expect(revsForTables(["future_table"])).toEqual([]);
  });

  it("status: 'not connected' outranks anything from the cycle", () => {
    expect(statusKey({ connected: false, state: "ok" })).toBe("sync.st.off");
    expect(statusKey({ connected: true, state: "offline" })).toBe("sync.st.offline");
    expect(statusKey({ connected: true, state: "off" })).toBe("sync.st.waiting");
  });

  it("last sync time is human-readable", () => {
    const now = 1_800_000_000_000;
    expect(ago(null, now, "uk")).toBe("");
    expect(ago(now - 10_000, now, "uk")).toBe("щойно");
    expect(ago(now - 5 * 60_000, now, "uk")).toBe("5 хв тому");
    expect(ago(now - 3 * 3_600_000, now, "en")).toBe("3 h ago");
  });

  it("a server string and a QR string are told apart; line breaks don't interfere", () => {
    expect(linkKind("wfsync1:abc\n def")).toBe("server");
    expect(linkKind("  wfsync1p:abc")).toBe("pair");
    expect(linkKind("https://sync.example")).toBeNull();
  });
});

describe("why the desktop is unreachable", () => {
  const c = (addr: string, kind: string) => ({ addr, result: { kind } as never });
  it("if any address answers, the desktop is back online", () => {
    expect(diagnosisVerdict([c("10.8.0.2:443", "timeout"), c("192.168.1.20:41000", "ok")])).toBe("ok");
  });
  it("certificate, revocation and a foreign network outweigh silence on other addresses", () => {
    expect(diagnosisVerdict([c("a", "timeout"), c("b", "cert")])).toBe("cert");
    expect(diagnosisVerdict([c("a", "refused"), c("b", "denied")])).toBe("denied");
    expect(diagnosisVerdict([c("a", "unreachable"), c("b", "forbidden")])).toBe("forbidden");
  });
  it("desktop on the network but not listening on the port: app closed or port changed", () => {
    expect(diagnosisVerdict([c("a", "timeout"), c("b", "refused")])).toBe("refused");
  });
  it("nobody answers: desktop is off or the phone is on another network", () => {
    expect(diagnosisVerdict([c("a", "timeout"), c("b", "unreachable")])).toBe("away");
    expect(diagnosisVerdict([])).toBe("away");
  });
  it("an unrecognized response: don't invent a reason", () => {
    expect(diagnosisVerdict([c("a", "other"), c("b", "timeout")])).toBe("other");
  });
});
