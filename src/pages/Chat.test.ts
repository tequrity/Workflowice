import { vi } from "vitest";
import { editKeys, keyAction, withKeys } from "./Chat";

const k = (over: Partial<Parameters<typeof keyAction>[0]> = {}) => ({
  key: "Enter",
  ctrlKey: false,
  shiftKey: false,
  metaKey: false,
  ...over,
});

describe("keyAction — input field keys", () => {
  it("Enter sends the entry", () => expect(keyAction(k())).toBe("send"));
  it("Ctrl+Enter inserts a line break", () => expect(keyAction(k({ ctrlKey: true }))).toBe("newline"));
  it("Shift+Enter inserts a line break", () => expect(keyAction(k({ shiftKey: true }))).toBe("newline"));
  it("Enter during IME composition does nothing", () => expect(keyAction(k({ isComposing: true }))).toBeNull());
  it("other keys are not handled", () => expect(keyAction(k({ key: "a" }))).toBeNull());
});

describe("withKeys — formatting button tooltip", () => {
  it("does not repeat keys already in the label", () =>
    expect(withKeys("Жирний (Ctrl+B)", "Ctrl+B")).toBe("Жирний (Ctrl+B)"));
  it("appends keys missing from the label", () =>
    expect(withKeys("Закреслений", "Ctrl+Shift+X")).toBe("Закреслений (Ctrl+Shift+X)"));
  it("without keys, just the label", () => expect(withKeys("Цитата")).toBe("Цитата"));
});

describe("editKeys — editing an entry or step", () => {
  const ev = (key: string, over: Record<string, unknown> = {}) => {
    const requestSubmit = vi.fn();
    const e = {
      key,
      ctrlKey: false,
      shiftKey: false,
      metaKey: false,
      preventDefault: vi.fn(),
      stopPropagation: vi.fn(),
      currentTarget: { form: { requestSubmit } },
      ...over,
    };
    return { e: e as unknown as Parameters<typeof editKeys>[0], requestSubmit };
  };
  it("Enter saves", () => {
    const { e, requestSubmit } = ev("Enter");
    const cancel = vi.fn();
    editKeys(e, cancel);
    expect(requestSubmit).toHaveBeenCalled();
    expect(cancel).not.toHaveBeenCalled();
  });
  it("Shift+Enter adds a new line and does not save", () => {
    const { e, requestSubmit } = ev("Enter", { shiftKey: true });
    editKeys(e, vi.fn());
    expect(requestSubmit).not.toHaveBeenCalled();
  });
  it("Esc cancels and does not propagate", () => {
    const { e } = ev("Escape");
    const cancel = vi.fn();
    editKeys(e, cancel);
    expect(cancel).toHaveBeenCalled();
    expect(e.stopPropagation).toHaveBeenCalled();
  });
});
