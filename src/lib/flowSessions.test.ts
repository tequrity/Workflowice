import { describe, expect, it } from "vitest";
import { compactCommand, copyName, isAgentCli, isLong, LONG_CONTEXT, LONG_FILE, sizeLabel } from "./flowSessions";

describe("channel sessions", () => {
  it("compacts with each agent's own command", () => {
    expect(compactCommand("claude")).toBe("/compact");
    expect(compactCommand("gemini")).toBe("/compress");
    expect(compactCommand("custom")).toBeNull();
  });

  it("counts only agent CLIs as having sessions", () => {
    expect(isAgentCli({ agent: "codex", command: "" })).toBe(true);
    expect(isAgentCli({ agent: "custom", command: "" })).toBe(false);
    expect(isAgentCli({ agent: "local", command: "" })).toBe(false);
  });

  it("calls a conversation long by its context, or by its size when that is unknown", () => {
    expect(isLong({ bytes: 10 }, LONG_CONTEXT)).toBe(true);
    expect(isLong({ bytes: LONG_FILE * 2 }, LONG_CONTEXT - 1)).toBe(false);
    expect(isLong({ bytes: LONG_FILE }, null)).toBe(true);
    expect(isLong(undefined, null)).toBe(false);
  });

  it("names a channel copy with the next free number", () => {
    expect(copyName("Site", [])).toBe("Site (2)");
    expect(copyName("Site", ["Site (2)"])).toBe("Site (3)");
    expect(copyName("Site (2)", ["Site (2)"])).toBe("Site (3)");
  });

  it("shows sizes briefly", () => {
    expect(sizeLabel(100, "en")).toBe("1 kB");
    expect(sizeLabel(3.4 * 1024 * 1024, "en")).toBe("3.4 MB");
    expect(sizeLabel(1.8 * 1024 * 1024, "uk")).toMatch(/^1,8\s?МБ$/);
  });
});
