// Profile menu: "Add profile" locks the current one, and the user must be told before, not after.
import { fireEvent, render, screen, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

const app = {
  me: { id: "p1", name: "Тестер", login: "tester", color: "#888" },
  profiles: { profiles: [{ id: "p1", name: "Тестер", color: "#888" }] },
  settings: {},
  lock: vi.fn(),
};
vi.mock("../state/app", () => ({ useApp: () => app }));
const { ProfileMenu } = await import("./Profiles");

describe("profile menu", () => {
  it("'Add profile' first warns that the current profile will be locked", () => {
    const onAdd = vi.fn();
    render(<ProfileMenu onSwitch={vi.fn()} onAdd={onAdd} />);
    fireEvent.click(screen.getByRole("button", { name: /Тестер/ }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Додати профіль" }));
    expect(onAdd).not.toHaveBeenCalled();
    const dlg = screen.getByRole("dialog");
    expect(dlg.textContent).toContain("«Тестер» буде заблоковано");
    fireEvent.click(within(dlg).getByRole("button", { name: "Додати профіль" }));
    expect(onAdd).toHaveBeenCalledOnce();
  });

  it("'Cancel' keeps the user in the current profile", () => {
    const onAdd = vi.fn();
    render(<ProfileMenu onSwitch={vi.fn()} onAdd={onAdd} />);
    fireEvent.click(screen.getByRole("button", { name: /Тестер/ }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Додати профіль" }));
    fireEvent.click(screen.getByRole("button", { name: "Скасувати" }));
    expect(onAdd).not.toHaveBeenCalled();
    expect(screen.queryByRole("dialog")).toBeNull();
  });
});
