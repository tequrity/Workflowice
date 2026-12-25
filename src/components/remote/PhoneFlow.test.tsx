// Flow on a phone: which computer and channel is open, and that nothing is shown before the person confirms.
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Station } from "../../lib/remoteStore";
import { channel, station } from "./fixtures";

let stations: Station[] | null = [];
const confirmed = vi.fn();
vi.mock("../../lib/remoteStore", async (orig) => ({
  ...(await orig<object>()),
  useStations: () => stations,
  confirmed,
  refreshComputers: async () => {},
}));
vi.mock("./channel/RemoteStage", () => ({
  RemoteStage: (p: { station: Station; channel: { uid: string }; view: string }) => (
    <p>{`stage ${p.station.computer.id}/${p.channel.uid} ${p.view}`}</p>
  ),
}));
vi.mock("./channel/RemoteFiles", () => ({ RemoteFiles: () => <p>files</p> }));
vi.mock("./pair/ConfirmPresence", () => ({
  ConfirmPresence: (p: { onConfirmed: () => void; onAddAgain: () => void }) => (
    <>
      <button onClick={p.onConfirmed}>confirm me</button>
      <button onClick={p.onAddAgain}>add again</button>
    </>
  ),
}));
vi.mock("./pair/AddComputer", () => ({ AddComputer: () => <p>adding</p> }));
let secure = true;
vi.mock("../../lib/secureScreen", () => ({ useSecureScreen: () => secure }));
const setSetting = vi.fn<(...a: unknown[]) => Promise<unknown>>(async () => {});
const app = {
  settings: {} as Record<string, unknown>,
  setSetting,
  setHelpOpen: vi.fn(),
  fail: vi.fn(),
  toast: vi.fn(),
};
vi.mock("../../state/app", () => ({ useApp: () => app }));
const { PhoneFlow } = await import("./PhoneFlow");

const show = async () => {
  const view = render(<PhoneFlow />);
  await act(async () => {});
  return view;
};
beforeEach(() => {
  vi.clearAllMocks();
  app.settings = {};
  secure = true;
  stations = [
    station("a", { channels: [channel("api"), channel("shop", { waiting: true }), channel("sh", { agent: null })] }),
    station("b", { channels: [channel("video")] }),
  ];
});
afterEach(cleanup);

describe("Flow on a phone", () => {
  it("without computers leads to adding one", async () => {
    stations = [];
    await show();
    fireEvent.click(screen.getByRole("button", { name: "Додати комп'ютер" }));
    expect(screen.getByText("adding")).toBeTruthy();
  });

  it("shows neither channels nor the chat before the person has confirmed", async () => {
    stations = [station("a", { contact: "confirm", channels: [channel("private-name")] })];
    const { container } = await show();
    expect(container.textContent).not.toContain("private-name");
    expect(container.textContent).not.toContain("stage");
    fireEvent.click(screen.getByText("confirm me"));
    expect(confirmed).toHaveBeenCalledWith("a");
  });

  it("draws nothing while the window is not protected from screenshots", async () => {
    secure = false;
    const { container } = await show();
    expect(container.textContent).toBe("");
  });

  it("leads to adding the computer again when the phone's key is no longer good", async () => {
    stations = [station("a", { contact: "confirm" })];
    await show();
    fireEvent.click(screen.getByText("add again"));
    expect(screen.getByText("adding")).toBeTruthy();
  });

  it("puts the channels that wait first", async () => {
    await show();
    const strip = screen.getByRole("group", { name: "Канали" });
    const names = within(strip)
      .getAllByRole("button")
      .map((b) => b.textContent);
    expect(names).toEqual(["", "shop", "api", "sh"]);
  });

  it("stays on its channel when another one begins to wait, so no answer goes to the wrong agent", async () => {
    stations = [station("a", { channels: [channel("api"), channel("shop")] })];
    const { rerender } = await show();
    expect(screen.getByText("stage a/api chat")).toBeTruthy();
    stations = [station("a", { channels: [channel("api"), channel("shop", { waiting: true })] })];
    rerender(<PhoneFlow />);
    expect(screen.getByText("stage a/api chat")).toBeTruthy();
    stations = [station("a", { channels: [channel("shop", { waiting: true })] })];
    rerender(<PhoneFlow />);
    expect(screen.queryByText(/^stage/)).toBeNull();
    expect(screen.getByText(/Виберіть інший/)).toBeTruthy();
  });

  it("stays on its computer when another one answers first", async () => {
    stations = [station("a", { contact: "confirm" }), station("b", { contact: "offline" })];
    const { rerender } = await show();
    stations = [station("a", { contact: "offline" }), station("b", { channels: [channel("video")] })];
    rerender(<PhoneFlow />);
    expect(screen.getByRole("button", { name: /PC a/ })).toBeTruthy();
    expect(screen.queryByText(/^stage/)).toBeNull();
  });

  it("closes what was open over the channel when the confirmation lapses", async () => {
    app.settings = { remoteOpen: { computer: "a", channels: { a: "api" } } };
    const { rerender } = await show();
    fireEvent.click(screen.getByRole("button", { name: "Дії з каналом" }));
    fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: /Пошук/ }));
    expect(screen.getByRole("dialog")).toBeTruthy();
    stations = [station("a", { contact: "confirm" })];
    rerender(<PhoneFlow />);
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.getByText("confirm me")).toBeTruthy();
  });

  it("remembers the channel of each computer", async () => {
    app.settings = { remoteOpen: { computer: "b", channels: { a: "api" } } };
    await show();
    expect(screen.getByText("stage b/video chat")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /PC b/ }));
    fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: /PC a/ }));
    expect(screen.getByText("stage a/api chat")).toBeTruthy();
    expect(setSetting).toHaveBeenCalledWith("remoteOpen", { computer: "a", channels: { a: "api" } });
  });

  it("a plain terminal has no chat button and opens as a terminal", async () => {
    app.settings = { remoteOpen: { computer: "a", channels: { a: "sh" } } };
    await show();
    expect(screen.getByText("stage a/sh term")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Чат" })).toBeNull();
  });

  it("the system Back leads from the terminal to the chat", async () => {
    app.settings = { remoteOpen: { computer: "a", channels: { a: "api" } } };
    const { container } = await show();
    expect(container.querySelector("[data-back]")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Термінал" }));
    expect(screen.getByText("stage a/api term")).toBeTruthy();
    fireEvent.click(container.querySelector("[data-back]")!);
    expect(screen.getByText("stage a/api chat")).toBeTruthy();
  });

  it("a device that may only watch gets no actions that change anything", async () => {
    stations = [station("a", { level: "view", channels: [channel("api")] })];
    await show();
    fireEvent.click(screen.getByRole("button", { name: "Дії з каналом" }));
    const menu = screen.getByRole("dialog").textContent!;
    for (const word of ["Нова сесія", "Зупинити", "Перейменувати", "Видалити"]) expect(menu).not.toContain(word);
  });

  it("keeps the channel on the screen while the connection is being restored", async () => {
    stations = [station("a", { contact: "waiting", channels: [channel("api")] })];
    await show();
    expect(screen.getByText("stage a/api chat")).toBeTruthy();
    expect(screen.getByRole("status").textContent).toContain("PC a");
  });
});
