// "Settings → Flow": quick commands and model prices. Focus goes to the new row, deleting and resetting are confirmed,
// a negative price is not saved.
import { fireEvent, render, screen, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const setSetting = vi.fn<(k: string, v: unknown) => Promise<void>>(async () => {});
const app = { settings: {} as Record<string, unknown>, setSetting, fail: vi.fn() };
vi.mock("../state/app", () => ({ useApp: () => app }));
const { SnippetsSettings } = await import("./SnippetsSettings");
const { PricesSettings, priceOk } = await import("./PricesSettings");

beforeEach(() => {
  setSetting.mockClear();
  app.settings = {
    flowSnippets: [{ name: "Тести", text: "запусти тести", enter: true }],
    flowPrices: [{ model: "model-x", input: 3, output: 15, write5m: 0, write1h: 0, read: 0 }],
  };
});

describe("quick commands", () => {
  it("a new command gets focus in its name right away", () => {
    render(<SnippetsSettings />);
    fireEvent.click(screen.getByRole("button", { name: "Додати команду" }));
    const names = screen.getAllByRole("textbox", { name: "Назва на кнопці" });
    expect(document.activeElement).toBe(names.at(-1));
  });

  it("a command with text is deleted only after confirmation", () => {
    render(<SnippetsSettings />);
    fireEvent.click(screen.getByRole("button", { name: "Видалити: Тести" }));
    expect(setSetting).not.toHaveBeenCalled();
    const dlg = screen.getByRole("dialog");
    expect(dlg.textContent).toContain("«Тести»");
    fireEvent.click(within(dlg).getByRole("button", { name: "Видалити" }));
    expect(setSetting).toHaveBeenCalledWith("flowSnippets", []);
  });

  it("an empty row is deleted without asking", () => {
    render(<SnippetsSettings />);
    fireEvent.click(screen.getByRole("button", { name: "Додати команду" }));
    fireEvent.click(screen.getByRole("button", { name: "Видалити: без назви" }));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.getAllByRole("textbox", { name: "Назва на кнопці" })).toHaveLength(1);
  });

  it("'Default commands' asks first because custom ones will be lost", () => {
    render(<SnippetsSettings />);
    fireEvent.click(screen.getByRole("button", { name: "Стандартні команди" }));
    expect(setSetting).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Скасувати" }));
    expect(setSetting).not.toHaveBeenCalled();
  });
});

describe("model prices", () => {
  it("a price is a non-negative number only", () => {
    expect(priceOk("3")).toBe(true);
    expect(priceOk("0")).toBe(true);
    expect(priceOk("-1")).toBe(false);
    expect(priceOk("")).toBe(false);
    expect(priceOk("abc")).toBe(false);
  });

  it("a negative price is highlighted and not saved, and the field does not jump to 0", () => {
    render(<PricesSettings />);
    const cell = screen.getByRole("spinbutton", { name: "model-x: Вхід" }) as HTMLInputElement;
    fireEvent.change(cell, { target: { value: "-2" } });
    expect(cell.getAttribute("aria-invalid")).toBe("true");
    expect(setSetting).not.toHaveBeenCalled();
    fireEvent.change(cell, { target: { value: "2.5" } });
    expect(cell.getAttribute("aria-invalid")).toBeNull();
    expect(setSetting).toHaveBeenLastCalledWith("flowPrices", [
      expect.objectContaining({ model: "model-x", input: 2.5 }),
    ]);
  });

  it("an empty field does not turn into 0 while the user is typing", () => {
    render(<PricesSettings />);
    const cell = screen.getByRole("spinbutton", { name: "model-x: Вихід" }) as HTMLInputElement;
    fireEvent.change(cell, { target: { value: "" } });
    expect(cell.value).toBe("");
    expect(setSetting).not.toHaveBeenCalled();
    fireEvent.blur(cell);
    expect(cell.value).toBe("15");
  });

  it("a model is deleted only after confirmation", () => {
    render(<PricesSettings />);
    fireEvent.click(screen.getByRole("button", { name: "Видалити: model-x" }));
    expect(setSetting).not.toHaveBeenCalled();
    fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Видалити" }));
    expect(setSetting).toHaveBeenCalledWith("flowPrices", []);
  });
});
