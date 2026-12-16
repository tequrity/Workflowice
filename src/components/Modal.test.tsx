import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { Modal } from "./ui";

describe("modal dialog", () => {
  it("renders into <body>, not inside the card - in Frosted Glass a blurred card squeezed the dialog to its width", () => {
    const { container } = render(
      <div className="content-card">
        <Modal title="Подія" onClose={vi.fn()}>
          вміст
        </Modal>
      </div>,
    );
    const dialog = screen.getByRole("dialog");
    expect(container.contains(dialog)).toBe(false);
    expect(dialog.closest(".backdrop")?.parentElement).toBe(document.body);
  });

  it("a new close function (owner re-render) doesn't move the cursor to the first field", () => {
    const { rerender } = render(
      <Modal title="Т" onClose={() => {}}>
        <input aria-label="А" />
        <input aria-label="Б" />
      </Modal>,
    );
    const b = screen.getByRole("textbox", { name: "Б" });
    b.focus();
    rerender(
      <Modal title="Т" onClose={() => {}}>
        <input aria-label="А" />
        <input aria-label="Б" />
      </Modal>,
    );
    expect(document.activeElement).toBe(b);
  });
  it("Esc without an open calendar closes the dialog", () => {
    const close = vi.fn();
    render(
      <Modal title="Т" onClose={close}>
        <input aria-label="А" />
      </Modal>,
    );
    fireEvent.keyDown(window, { key: "Escape" });
    expect(close).toHaveBeenCalled();
  });
});

describe("nested dialogs", () => {
  it("Esc closes only the top dialog - a confirmation over the event dialog doesn't lose the edit", () => {
    const outer = vi.fn();
    const inner = vi.fn();
    render(
      <Modal title="Подія" onClose={outer}>
        <input aria-label="А" />
        <Modal title="Змінити повторювану подію" onClose={inner}>
          <button>Так</button>
        </Modal>
      </Modal>,
    );
    fireEvent.keyDown(window, { key: "Escape" });
    expect(inner).toHaveBeenCalledTimes(1);
    expect(outer).not.toHaveBeenCalled();
  });

  it("after the top one closes, Esc closes the lower one", () => {
    const outer = vi.fn();
    const { rerender } = render(
      <Modal title="Подія" onClose={outer}>
        <Modal title="Т" onClose={() => {}}>
          в
        </Modal>
      </Modal>,
    );
    rerender(
      <Modal title="Подія" onClose={outer}>
        без вкладеного
      </Modal>,
    );
    fireEvent.keyDown(window, { key: "Escape" });
    expect(outer).toHaveBeenCalledTimes(1);
  });
});

describe("keyboard in a dialog", () => {
  it("Tab from the last field wraps to the first, Shift+Tab from the first to the last: focus doesn't escape to the page below", () => {
    render(
      <Modal title="Т" onClose={vi.fn()}>
        <input aria-label="А" />
        <input aria-label="Б" />
      </Modal>,
    );
    const els = [...screen.getByRole("dialog").querySelectorAll<HTMLElement>("a[href], button, input")];
    const [first, last] = [els[0], els[els.length - 1]];
    last.focus();
    fireEvent.keyDown(window, { key: "Tab" });
    expect(document.activeElement).toBe(first);
    fireEvent.keyDown(window, { key: "Tab", shiftKey: true });
    expect(document.activeElement).toBe(last);
  });
});

describe("Shift+Tab in WebKitGTK", () => {
  it("key=Unidentified, code=Tab also stays in the dialog", () => {
    render(
      <Modal title="Т" onClose={vi.fn()}>
        <input aria-label="А" />
      </Modal>,
    );
    const els = [...screen.getByRole("dialog").querySelectorAll<HTMLElement>("button, input")];
    els[0].focus();
    fireEvent.keyDown(window, { key: "Unidentified", code: "Tab", shiftKey: true });
    expect(document.activeElement).toBe(els[els.length - 1]);
  });
});
