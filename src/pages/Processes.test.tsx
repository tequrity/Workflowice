import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

vi.mock("../state/app", () => ({ useApp: () => ({}) }));
vi.mock("../layout/Shell", () => ({ TopBar: () => null }));
const { StepEditor } = await import("./Processes");

describe("process step field", () => {
  it("after 'Add step' the fields are empty and the cursor is in the title, so the next step can be typed right away", () => {
    const onSave = vi.fn();
    render(<StepEditor onSave={onSave} />);
    const title = screen.getByLabelText("Що зроблено") as HTMLInputElement;
    fireEvent.change(title, { target: { value: "Перший" } });
    fireEvent.submit(title.form!);
    expect(onSave).toHaveBeenCalledWith("Перший", "");
    expect(title.value).toBe("");
    expect(document.activeElement).toBe(title);
  });
  it("Esc cancels editing", () => {
    const onCancel = vi.fn();
    render(<StepEditor step={{ id: 1, title: "Крок", body: "" } as never} onSave={vi.fn()} onCancel={onCancel} />);
    fireEvent.keyDown(screen.getByLabelText("Що зроблено"), { key: "Escape" });
    expect(onCancel).toHaveBeenCalled();
  });
  it("the sub-step form opens with the cursor in the title", () => {
    render(<StepEditor onSave={vi.fn()} onCancel={vi.fn()} />);
    expect(document.activeElement).toBe(screen.getByLabelText("Що зроблено"));
  });
});
