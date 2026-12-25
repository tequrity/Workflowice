import { fireEvent, render } from "@testing-library/react";
import { useEffect } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Message } from "../api";
import { recall, restore } from "../lib/snapshot";

vi.mock("../state/app", () => ({
  useApp: () => ({
    day: "2026-12-04",
    fail: vi.fn(),
    bump: vi.fn(),
    setOpenProcess: vi.fn(),
    setPage: vi.fn(),
    toast: vi.fn(),
    settings: {},
  }),
}));
const platform = { android: false };
vi.mock("../lib/platform", async (orig) => ({
  ...(await orig<typeof import("../lib/platform")>()),
  isAndroid: () => platform.android,
}));
const { Composer } = await import("../pages/Chat");

const msg = {
  id: 1,
  day: "2026-12-04",
  kind: "text",
  body: "Рецепт випічки",
  createdAt: 0,
  attachments: [],
  steps: [
    {
      id: 7,
      refType: "message",
      refId: 1,
      parentId: null,
      position: 1,
      title: "Спекти рулети",
      body: "",
      createdAt: 0,
      updatedAt: 0,
    },
  ],
} as unknown as Message;

describe("chat input field", () => {
  it("choosing a step as a sub-item returns the cursor to the field so typing can continue", () => {
    const p = { onSent: vi.fn(), onGeneral: vi.fn(), onUp: vi.fn(), target: msg };
    const { rerender, container } = render(<Composer {...p} targetStep={null} />);
    const other = document.createElement("button");
    document.body.appendChild(other);
    other.focus();
    rerender(<Composer {...p} targetStep={7} />);
    expect(document.activeElement).toBe(container.querySelector("textarea"));
  });

  it("on desktop the input is focused right away, ready for typing", () => {
    platform.android = false;
    const { container } = render(
      <Composer onSent={vi.fn()} onGeneral={vi.fn()} onUp={vi.fn()} target={null} targetStep={null} />,
    );
    expect(document.activeElement).toBe(container.querySelector("textarea"));
  });

  it("on a phone opening the chat does not raise the keyboard; it appears only on tap", () => {
    platform.android = true;
    (document.activeElement as HTMLElement | null)?.blur();
    const { container } = render(
      <Composer onSent={vi.fn()} onGeneral={vi.fn()} onUp={vi.fn()} target={null} targetStep={null} />,
    );
    expect(document.activeElement).not.toBe(container.querySelector("textarea"));
    platform.android = false;
  });

  it("an unfinished draft is not lost after leaving the page and coming back", () => {
    const p = { onSent: vi.fn(), onGeneral: vi.fn(), onUp: vi.fn(), target: null, targetStep: null };
    const first = render(<Composer {...p} />);
    fireEvent.change(first.container.querySelector("textarea")!, { target: { value: "Рецепт випічки — до п'ятниці" } });
    first.unmount();
    const again = render(<Composer {...p} />);
    expect(again.container.querySelector("textarea")!.value).toBe("Рецепт випічки — до п'ятниці");
  });

  it("a table from the clipboard is pasted as a markdown table, not merged text", () => {
    const p = { onSent: vi.fn(), onGeneral: vi.fn(), onUp: vi.fn(), target: null, targetStep: null };
    const { container } = render(<Composer {...p} />);
    const ta = container.querySelector("textarea")!;
    fireEvent.change(ta, { target: { value: "" } });
    const data: Record<string, string> = { "text/plain": "Дата\tСума\n28.11\t12 480,00", "text/html": "" };
    fireEvent.paste(ta, { clipboardData: { files: [], getData: (k: string) => data[k] ?? "" } });
    expect(ta.value).toBe("| Дата | Сума |\n| --- | --- |\n| 28.11 | 12 480,00 |\n");
  });
});

describe("the unfinished draft", () => {
  afterEach(() => restore(null));
  const props = { onSent: vi.fn(), onGeneral: vi.fn(), onUp: vi.fn(), target: null, targetStep: null };

  it("typing keeps it, clearing the field drops it", () => {
    const { container } = render(<Composer {...props} />);
    const field = container.querySelector("textarea")!;
    fireEvent.change(field, { target: { value: "недописане" } });
    expect(recall("chatDraft")).toBe("недописане");
    fireEvent.change(field, { target: { value: "" } });
    expect(recall("chatDraft")).toBeUndefined();
  });

  it("a snapshot restored between the first render and its effects is not erased by the empty field", () => {
    const Restore = () => {
      useEffect(() => restore({ chatDraft: "з минулого разу" }), []);
      return null;
    };
    render(
      <>
        <Restore />
        <Composer {...props} />
      </>,
    );
    expect(recall("chatDraft")).toBe("з минулого разу");
  });
});
