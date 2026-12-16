// Rolling-drum timer digits (Grimoire).
import { render } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { Roll } from "./Roll";

const root = document.documentElement;
afterEach(() => {
  delete root.dataset.style;
  delete root.dataset.fx;
});

describe("rolling-drum digits", () => {
  it("plain text in other styles", () => {
    root.dataset.style = "heraldic";
    root.dataset.fx = "on";
    const { container } = render(
      <span>
        <Roll text="1:05:09" />
      </span>,
    );
    expect(container.innerHTML).toBe("<span>1:05:09</span>");
  });

  it("Grimoire without animation (Reduce motion or strength 0) — plain text", () => {
    root.dataset.style = "grimoire";
    root.dataset.fx = "off";
    const { container } = render(
      <span>
        <Roll text="1:05:09" />
      </span>,
    );
    expect(container.querySelector(".roll")).toBeNull();
  });

  it("Grimoire: each digit is its own drum; a screen reader hears the time as one string", () => {
    root.dataset.style = "grimoire";
    root.dataset.fx = "on";
    const { container } = render(<Roll text="1:05:09" />);
    expect(container.querySelector(".sr-only")?.textContent).toBe("1:05:09");
    expect(container.querySelector("[aria-hidden]")?.textContent).toBe("1:05:09");
    expect(container.querySelectorAll(".roll-d")).toHaveLength(5);
    expect(container.querySelectorAll(".roll-s")).toHaveLength(2);
  });

  it("when the time changes only the changed digit rolls — the rest stay the same nodes", () => {
    root.dataset.style = "grimoire";
    root.dataset.fx = "on";
    const { container, rerender } = render(<Roll text="1:05:09" />);
    const before = [...container.querySelectorAll("[aria-hidden] > span")];
    rerender(<Roll text="1:05:10" />);
    const after = [...container.querySelectorAll("[aria-hidden] > span")];
    expect(after.slice(0, 5)).toEqual(before.slice(0, 5));
    expect(after[5]).not.toBe(before[5]);
    expect(after[6]).not.toBe(before[6]);
  });
});
