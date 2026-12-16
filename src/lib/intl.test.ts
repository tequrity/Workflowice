import { describe, expect, it } from "vitest";
import { dateFormat } from "./intl";

describe("shared date formatters", () => {
  it("same language and options — the same formatter, no new ICU each time", () => {
    expect(dateFormat("uk-UA", { month: "long" })).toBe(dateFormat("uk-UA", { month: "long" }));
    expect(dateFormat("uk-UA", { month: "long" })).not.toBe(dateFormat("en-US", { month: "long" }));
    expect(dateFormat("uk-UA", { month: "long" })).not.toBe(dateFormat("uk-UA", { month: "short" }));
  });

  it("formats the same way as toLocaleDateString with the same options", () => {
    const d = new Date(2026, 11, 4);
    const opts: Intl.DateTimeFormatOptions = { weekday: "short", day: "numeric", month: "long", year: "numeric" };
    expect(dateFormat("uk-UA", opts).format(d)).toBe(d.toLocaleDateString("uk-UA", opts));
  });
});
