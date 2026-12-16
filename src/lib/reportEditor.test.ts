import { Editor } from "@tiptap/core";
import { describe, expect, it } from "vitest";
import { reportExtensions } from "./reportEditor";

const roundTrip = (content: string) =>
  new Editor({ extensions: reportExtensions, content, contentType: "markdown" }).getMarkdown();

describe("report editor", () => {
  it("keeps a table inside a report entry instead of dropping it on save", () => {
    const md = roundTrip(
      "- Orders for the week:\n  \n  | Date | Customer |\n  | --- | --- |\n  | 17.12 | Example Cafe |\n- Winter menu",
    );
    expect(md).toMatch(/^- Orders for the week:$/m);
    expect(md).toMatch(/^ {2}\| 17\.12 \| Example Cafe \|$/m);
    expect(md).toMatch(/^- Winter menu$/m);
    expect(roundTrip(md)).toBe(md);
  });

  it("keeps nested items, formatting and links", () => {
    const md = "- **Cake** for ~~noon~~ [recipe](https://example.org/cake)\n  - bake\n    - cool down\n- Mail";
    expect(roundTrip(md)).toBe(md);
  });
});
