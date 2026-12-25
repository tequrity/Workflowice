// The list of channels on other computers: numbering, what can be done where, and that closing takes the menu.
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { channel, station } from "./fixtures";

const call = vi.fn<(...a: unknown[]) => Promise<unknown>>(async () => ({ channels: [] }));
vi.mock("../../api/remote", async (orig) => ({ ...(await orig<object>()), remote: { call } }));
vi.mock("../../state/app", () => ({ useApp: () => ({ fail: vi.fn() }) }));
const { RemoteGroups } = await import("./RemoteGroups");

const on = { onPick: vi.fn(), onFold: vi.fn(), onMenu: vi.fn(), onNew: vi.fn() };
const show = (stations: ReturnType<typeof station>[], folded: string[] = []) =>
  render(<RemoteGroups stations={stations} folded={folded} pick={null} first={3} {...on} />);
afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

const two = () => [
  station("a", { channels: [channel("x"), channel("y")] }),
  station("b", { channels: [channel("z")] }),
];

it("numbers the channels after this computer's own, through all groups", () => {
  const { container } = show(two());
  expect([...container.querySelectorAll(".flow-key")].map((k) => k.textContent)).toEqual(["4", "5", "6"]);
});

it("opens the channel of the computer it is under", () => {
  show(two());
  fireEvent.click(screen.getByText("z"));
  expect(on.onPick).toHaveBeenCalledWith({ computer: "b", uid: "z" });
});

it("a folded group says how many agents wait in it", () => {
  show([station("a", { channels: [channel("x", { waiting: true })] })], ["a"]);
  expect(screen.queryByText("x")).toBeNull();
  expect(screen.getByText("PC a").closest("button")!.textContent).toContain("1");
});

it("a computer that doesn't answer has no channels but can be opened to see why", () => {
  show([station("a", { contact: "offline", channels: null })]);
  fireEvent.click(screen.getByRole("button", { name: /PC a/ }));
  expect(on.onPick).toHaveBeenCalledWith({ computer: "a", uid: null });
});

it("only a computer that lets this one control it offers a new channel", () => {
  show([station("a", { level: "view", channels: [channel("x")] }), station("b", { channels: [] })]);
  const add = screen.getAllByRole("button", { name: /Новий канал/ });
  expect(add).toHaveLength(1);
  fireEvent.click(add[0]);
  expect(on.onNew.mock.calls[0][0].computer.id).toBe("b");
});

it("a middle click closes nothing on another computer", () => {
  show(two());
  fireEvent(screen.getByText("x"), new MouseEvent("auxclick", { bubbles: true, button: 1 }));
  expect(call).not.toHaveBeenCalled();
});
