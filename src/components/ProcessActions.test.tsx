import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ProcessItem } from "../api";

const api = vi.hoisted(() => ({
  taskAction: vi.fn().mockResolvedValue({}),
  startTask: vi.fn().mockResolvedValue({ id: 77 }),
  cancelProcess: vi.fn().mockResolvedValue(undefined),
  setEventStatus: vi.fn().mockResolvedValue({}),
}));
vi.mock("../api", () => ({ api }));
vi.mock("../state/app", () => ({ useApp: () => ({ fail: vi.fn() }) }));
const { ProcessActions, processActions } = await import("./ProcessActions");

const item = (p: Partial<ProcessItem>): ProcessItem =>
  ({ refType: "task", refId: 5, title: "Мапа", day: "2026-12-17", state: "running", steps: 0, ...p }) as ProcessItem;
const keys = (p: Partial<ProcessItem>) => processActions(item(p), ((k: string) => k) as never).map((a) => a.key);

describe("process actions", () => {
  beforeEach(() => vi.clearAllMocks());

  it("every state offers only what can be done from it", () => {
    expect(keys({ state: "running" })).toEqual(["pause", "finish", "cancel"]);
    expect(keys({ state: "paused" })).toEqual(["resume", "finish", "cancel"]);
    expect(keys({ state: "done" })).toEqual(["resume", "cancel"]);
    expect(keys({ state: "done", cancelled: true })).toEqual(["restore"]);
    expect(keys({ refType: "message", state: "note" })).toEqual(["start", "cancel"]);
    expect(keys({ refType: "message", state: "note", cancelled: true })).toEqual(["restore"]);
    expect(keys({ refType: "event", state: "planned" })).toEqual(["start", "finish", "cancel"]);
    expect(keys({ refType: "event", state: "in_progress" })).toEqual(["pause", "finish", "cancel"]);
    expect(keys({ refType: "event", state: "missed" })).toEqual(["start", "restore"]);
  });

  it("cancel and restore go to the core with the process they belong to", async () => {
    const done = vi.fn();
    const { rerender } = render(<ProcessActions item={item({})} onDone={done} />);
    fireEvent.click(screen.getByRole("button", { name: "Скасувати процес" }));
    expect(api.cancelProcess).toHaveBeenCalledWith("task", 5, true);
    await waitFor(() => expect(done).toHaveBeenCalledWith(undefined));
    rerender(<ProcessActions item={item({ cancelled: true, state: "done" })} onDone={done} />);
    fireEvent.click(screen.getByRole("button", { name: "Повернути процес" }));
    expect(api.cancelProcess).toHaveBeenCalledWith("task", 5, false);
  });

  it("a click on a card's button does not select the card; a started entry reports its new task", async () => {
    const select = vi.fn();
    const done = vi.fn();
    render(
      <div onClick={select}>
        <ProcessActions item={item({ refType: "message", refId: 9, state: "note" })} compact onDone={done} />
      </div>,
    );
    fireEvent.click(screen.getAllByRole("button")[0]);
    await waitFor(() => expect(done).toHaveBeenCalledWith(77));
    expect(select).not.toHaveBeenCalled();
  });
});
