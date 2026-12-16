import { describe, expect, it } from "vitest";
import { initials } from "./ui";

describe("avatar initials", () => {
  it("a regular name gives two letters", () => {
    expect(initials("Тестер Тестович")).toBe("ТТ");
    expect(initials("  ")).toBe("?");
  });
  it("a name starting with an emoji keeps the whole emoji, not half of it", () => {
    expect(initials("🧪🧪 Тестер")).toBe("🧪Т");
    expect(initials("👩‍💻 Оля")).toBe("👩‍💻О");
  });
});
