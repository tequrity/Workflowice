import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { NumberInput } from "./ui";

describe("NumberInput: number field with themed buttons instead of native spinners", () => {
  it("▲ and ▼ change the value by one step", () => {
    const on = vi.fn();
    render(<NumberInput value={9} onChange={on} min={0} max={999} label="Скільки" />);
    fireEvent.click(screen.getByRole("button", { name: "Більше" }));
    fireEvent.click(screen.getByRole("button", { name: "Менше" }));
    expect(on.mock.calls).toEqual([[10], [8]]);
  });
  it("stays within bounds", () => {
    const on = vi.fn();
    render(<NumberInput value={0} onChange={on} min={0} max={5} label="Скільки" />);
    expect(screen.getByRole("button", { name: "Менше" })).toBeDisabled();
    fireEvent.change(screen.getByLabelText("Скільки"), { target: { value: "42" } });
    expect(on).toHaveBeenLastCalledWith(5);
  });
});
