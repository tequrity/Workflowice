// "Pause and quit": a timer that could not be paused must not be lost silently by closing the app.
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

let quitRequested: (e: { payload: { id: number; title: string }[] }) => void = () => {};
const api = {
  taskAction: vi.fn<(id: number, a: string) => Promise<void>>(async () => {}),
  appQuit: vi.fn(async () => {}),
  appQuitCancel: vi.fn(async () => {}),
  tasksOvernight: vi.fn(async () => ({ tasks: [], suggested: 0 })),
};
const fail = vi.fn();
vi.mock("@tauri-apps/api/core", async (orig) => ({ ...(await orig<object>()), isTauri: () => true }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (_: string, f: typeof quitRequested) => {
    quitRequested = f;
    return () => {};
  },
}));
vi.mock("../api", async (orig) => ({ ...(await orig<typeof import("../api")>()), api }));
vi.mock("../state/app", () => ({ useApp: () => ({ fail, bump: vi.fn(), lang: "uk" }) }));
const { WorkGuard } = await import("./WorkGuard");

const ask = () => {
  render(<WorkGuard />);
  act(() =>
    quitRequested({
      payload: [
        { id: 1, title: "Акт" },
        { id: 2, title: "Звірка" },
      ],
    }),
  );
};
beforeEach(() => vi.clearAllMocks());

describe("Pause and quit", () => {
  it("pauses every running task and quits", async () => {
    ask();
    fireEvent.click(screen.getByRole("button", { name: "Поставити на паузу й вийти" }));
    await waitFor(() => expect(api.appQuit).toHaveBeenCalledOnce());
    expect(api.taskAction.mock.calls).toEqual([
      [1, "pause"],
      [2, "pause"],
    ]);
    expect(fail).not.toHaveBeenCalled();
  });

  it("a failed pause is shown, the app stays open and only the unpaused task remains in the list", async () => {
    const boom = new Error("disk");
    api.taskAction.mockRejectedValueOnce(boom);
    ask();
    fireEvent.click(screen.getByRole("button", { name: "Поставити на паузу й вийти" }));
    await waitFor(() => expect(fail).toHaveBeenCalledExactlyOnceWith(boom));
    expect(api.taskAction).toHaveBeenCalledTimes(2);
    expect(api.appQuit).not.toHaveBeenCalled();
    expect(screen.getByText("Акт")).toBeInTheDocument();
    expect(screen.queryByText("Звірка")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Вийти" }));
    expect(api.appQuit).toHaveBeenCalledOnce();
  });
});
