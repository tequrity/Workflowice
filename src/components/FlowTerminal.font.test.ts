// When the terminal font loads after the terminal itself (a theme loads its own fonts, like Cathedral), the terminal
// re-measures its cell; other fonts do not trigger a repaint.
import { describe, expect, it, vi } from "vitest";

vi.mock("../state/app", () => ({ useApp: () => ({}) }));
const { isTermFont } = await import("./FlowTerminal");

describe("isTermFont", () => {
  it("JetBrains Mono triggers it, quoted or not", () => {
    expect(isTermFont([{ family: "JetBrains Mono" }])).toBe(true);
    expect(isTermFont([{ family: "Alegreya" }, { family: '"JetBrains Mono"' }])).toBe(true);
  });
  it("theme fonts do not", () => {
    expect(isTermFont([{ family: "Cormorant SC" }, { family: "Doto" }])).toBe(false);
    expect(isTermFont([])).toBe(false);
  });
});
