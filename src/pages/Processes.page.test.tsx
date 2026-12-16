// Processes page: steps belong to the selected record.
import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

const app = { day: "2026-12-06", fail: vi.fn(), bump: vi.fn(), rev: {}, openProcess: null, setOpenProcess: vi.fn() };
vi.mock("../state/app", () => ({ useApp: () => app }));
vi.mock("../layout/Shell", () => ({ TopBar: () => null }));
const item = (refId: number, title: string) => ({
  refType: "message",
  refId,
  title,
  day: "2026-12-06",
  state: "",
  steps: 1,
  messageId: refId,
});
const step = (id: number, refId: number, title: string) => ({
  id,
  refType: "message",
  refId,
  parentId: null,
  position: 0,
  title,
  body: "",
  createdAt: 0,
  updatedAt: 0,
});
let releaseA!: (v: unknown) => void;
const api = {
  processItems: vi.fn(async () => [item(1, "Запис А"), item(2, "Запис Б")]),
  steps: vi.fn((_t: string, id: number) =>
    id === 1 ? new Promise((r) => (releaseA = r)) : Promise.resolve([step(20, 2, "Крок Б")]),
  ),
  moveStep: vi.fn<(id: number, dir: number) => Promise<unknown[]>>(async () => [
    step(21, 2, "Крок В"),
    step(20, 2, "Крок Б"),
  ]),
};
vi.mock("../api", () => ({ api, fileUrl: (s: string) => s }));
const { default: Processes } = await import("./Processes");

describe("process steps", () => {
  it("a late response for the previous record does not replace the selected record's steps", async () => {
    render(<Processes />);
    fireEvent.click(await screen.findByText("Запис А"));
    fireEvent.click(screen.getByText("Запис Б"));
    await screen.findByText("Крок Б");
    releaseA([step(10, 1, "Крок А")]);
    await new Promise((r) => setTimeout(r, 20));
    expect(screen.queryByText("Крок А")).toBeNull();
    expect(screen.getByText("Крок Б")).toBeInTheDocument();
  });

  it("after Up the focus stays on the step, and when the step becomes first it moves to Down", async () => {
    api.steps.mockImplementation(() => Promise.resolve([step(20, 2, "Крок Б"), step(21, 2, "Крок В")]));
    render(<Processes />);
    sessionStorage.clear();
    fireEvent.click((await screen.findAllByText("Запис Б"))[0]);
    await screen.findByText("Крок В");
    const up = screen.getAllByRole("button", { name: "Вище" })[1];
    up.focus();
    fireEvent.click(up);
    await new Promise((r) => setTimeout(r, 50));
    const row = document.querySelector('[data-step="21"]');
    expect(document.activeElement).toBe(row?.querySelector('[data-move="1"]'));
  });
});
