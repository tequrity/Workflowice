import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { Banner } from "./NoteBanner";

function setup() {
  const onMove = vi.fn();
  const { container } = render(<Banner src="x.png" y={0.5} onMove={onMove} onChange={vi.fn()} onRemove={vi.fn()} />);
  const el = container.querySelector(".note-banner") as HTMLElement;
  el.setPointerCapture = vi.fn();
  const drag = (dy: number) => {
    fireEvent.pointerDown(el, { clientY: 100, pointerId: 1 });
    fireEvent.pointerMove(el, { clientY: 100 + dy, pointerId: 1 });
    fireEvent.pointerUp(el, { pointerId: 1 });
  };
  return { el, onMove, drag };
}

describe("note banner", () => {
  it("without Change position, dragging does not move the banner", () => {
    const { el, onMove, drag } = setup();
    drag(-60);
    expect(onMove).not.toHaveBeenCalled();
    expect(el.style.backgroundPosition).toBe("center 50%");
  });

  it("in position mode the dragged position is saved with Save position", () => {
    const { el, onMove, drag } = setup();
    fireEvent.click(screen.getByText("Змінити положення"));
    drag(-60);
    expect(onMove).not.toHaveBeenCalled();
    fireEvent.click(screen.getByText("Зберегти положення"));
    expect(onMove).toHaveBeenCalledWith(0.8);
    expect(el.className).not.toContain("repositioning");
  });

  it("Cancel restores the previous position without saving", () => {
    const { el, onMove, drag } = setup();
    fireEvent.click(screen.getByText("Змінити положення"));
    drag(40);
    fireEvent.click(screen.getByText("Скасувати"));
    expect(onMove).not.toHaveBeenCalled();
    expect(el.style.backgroundPosition).toBe("center 50%");
  });
});
