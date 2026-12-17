import { describe, expect, it } from "vitest";
import { letterKey } from "./letterKey";

describe("letterKey", () => {
  it("a non-Latin layout gives the letter of the physical key", () => {
    expect(letterKey({ key: "М", code: "KeyV" })).toBe("v");
    expect(letterKey({ key: "с", code: "KeyC" })).toBe("c");
  });
  it("a Latin layout keeps its own letters", () => {
    expect(letterKey({ key: "V", code: "KeyV" })).toBe("v");
    expect(letterKey({ key: "v", code: "Period" })).toBe("v"); // Dvorak
  });
  it("other keys stay as they are", () => {
    expect(letterKey({ key: "Insert", code: "Insert" })).toBe("insert");
    expect(letterKey({ key: "ї", code: "BracketRight" })).toBe("ї");
  });
});
