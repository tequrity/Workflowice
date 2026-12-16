import { suggestLogin } from "./Onboarding";

describe("suggestLogin — login from a name", () => {
  it("transliterates Cyrillic from the first word", () => expect(suggestLogin("Олена Казкова")).toBe("olena"));
  it("drops the apostrophe and soft sign", () => expect(suggestLogin("Ґ'юль")).toBe("giul"));
  it("keeps only allowed characters", () => expect(suggestLogin("Anna!#")).toBe("anna"));
  it("truncates to 32 characters", () => expect(suggestLogin("a".repeat(50))).toHaveLength(32));
  it("an empty name gives an empty login", () => expect(suggestLogin("   ")).toBe(""));
});
