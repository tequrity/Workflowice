// The chat with an agent on another computer: what is sent, when nothing may be sent, and what a refusal leaves.
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { FeedItem } from "../../../api";
import type { RemoteChannel } from "../../../api/remote";
import type { Station } from "../../../lib/remoteStore";
import { channel, MENU, station } from "../fixtures";

const call = vi.fn();
const upload = vi.fn<(...a: unknown[]) => Promise<unknown>>(async () => "kept/a.txt");
vi.mock("../../../api/remote", async (orig) => ({ ...(await orig<object>()), remote: { call, upload } }));
const noteFault = vi.fn();
vi.mock("../../../lib/remoteStore", async (orig) => ({ ...(await orig<object>()), noteFault }));
const fail = vi.fn();
const toast = vi.fn();
vi.mock("../../../state/app", () => ({ useApp: () => ({ fail, toast }) }));
const { RemoteChat } = await import("./RemoteChat");

let lines: string[] = [];
let asks = false;
let items: FeedItem[] = [];
let refuse: Record<string, unknown> = {};
const sent = (op: string) => call.mock.calls.filter((c) => c[1] === op);

beforeEach(() => {
  localStorage.clear();
  sessionStorage.clear();
  lines = [];
  asks = false;
  items = [];
  refuse = {};
  vi.clearAllMocks();
  call.mockImplementation(async (_pc: string, op: string) => {
    if (refuse[op]) throw refuse[op];
    if (op === "screen") return { cols: 80, rows: 24, cursor: null, lines, hash: "h7", asks };
    if (op === "feed")
      return {
        supported: true,
        session: "s",
        stamp: "1",
        total: items.length,
        start: 0,
        items: structuredClone(items),
      };
    return {};
  });
});
afterEach(cleanup);

async function show(o: { s?: Partial<Station>; c?: Partial<RemoteChannel>; phone?: boolean } = {}) {
  const view = render(
    <RemoteChat
      station={station("a", o.s)}
      channel={channel("shop", o.c)}
      phone={o.phone ?? false}
      onTerminal={() => {}}
      onStart={() => {}}
    />,
  );
  await act(async () => {});
  return view;
}
const field = () => screen.getByRole("textbox");
const sendButton = () => screen.getByRole("button", { name: "Надіслати на «PC a»" });

describe("a message", () => {
  it("goes to that computer and channel, and the field becomes empty", async () => {
    await show();
    fireEvent.change(field(), { target: { value: " fix it " } });
    fireEvent.click(sendButton());
    await waitFor(() => expect(sent("sendMessage")).toHaveLength(1));
    expect(sent("sendMessage")[0]).toEqual(["a", "sendMessage", { channel: "shop", text: "fix it", files: [] }]);
    await waitFor(() => expect(field()).toHaveProperty("value", ""));
  });

  it("stays in the field when it wasn't taken", async () => {
    refuse.sendMessage = { code: "remote_offline", message: "x" };
    await show();
    fireEvent.change(field(), { target: { value: "keep me" } });
    fireEvent.click(sendButton());
    await waitFor(() => expect(fail).toHaveBeenCalled());
    expect(field()).toHaveProperty("value", "keep me");
    expect(noteFault).toHaveBeenCalledWith("a", refuse.sendMessage);
  });

  it("stays when the page is closed and opened again, but only in its own channel", async () => {
    const first = await show();
    fireEvent.change(field(), { target: { value: "draft" } });
    first.unmount();
    const again = await show();
    expect(field()).toHaveProperty("value", "draft");
    again.unmount();
    await show({ c: { uid: "other" } });
    expect(field()).toHaveProperty("value", "");
  });

  it("Enter sends on a computer and begins a new line on a phone", async () => {
    const pc = await show();
    fireEvent.change(field(), { target: { value: "one" } });
    fireEvent.keyDown(field(), { key: "Enter" });
    await waitFor(() => expect(sent("sendMessage")).toHaveLength(1));
    pc.unmount();
    await show({ phone: true });
    fireEvent.change(field(), { target: { value: "two" } });
    fireEvent.keyDown(field(), { key: "Enter" });
    await act(async () => {});
    expect(sent("sendMessage")).toHaveLength(1);
  });

  it("isn't sent while the connection is broken", async () => {
    await show({ s: { contact: "waiting" } });
    fireEvent.change(field(), { target: { value: "later" } });
    expect(sendButton()).toHaveProperty("disabled", true);
    fireEvent.keyDown(field(), { key: "Enter" });
    await act(async () => {});
    expect(call).not.toHaveBeenCalled();
  });

  it("takes the contents of a file along, not its path here", async () => {
    const { container } = await show();
    const picker = container.querySelector<HTMLInputElement>("input[type=file]")!;
    fireEvent.change(picker, { target: { files: [new File(["hi"], "a.txt")] } });
    await screen.findByText("a.txt");
    const [pc, uid, name, bytes] = upload.mock.calls[0];
    expect([pc, uid, name, new TextDecoder().decode(bytes as Uint8Array)]).toEqual(["a", "shop", "a.txt", "hi"]);
    fireEvent.click(sendButton());
    await waitFor(() => expect(sent("sendMessage")[0]?.[2]).toMatchObject({ files: ["kept/a.txt"] }));
  });
});

/** A button of a question that has just come takes no tap for a moment. */
const ready = async (name: string | RegExp) => {
  const b = await screen.findByRole<HTMLButtonElement>("button", { name });
  await waitFor(() => expect(b.disabled).toBe(false));
  return b;
};

describe("a question of the agent", () => {
  beforeEach(() => {
    lines = MENU;
    asks = true;
  });

  it("locks the field, so that a message never becomes an answer", async () => {
    await show({ c: { waiting: true } });
    await screen.findByText("Спершу дайте відповідь на запитання вище");
    expect(screen.queryByRole("textbox")).toBeNull();
  });

  it("is answered with the key of the option and the screen the person saw", async () => {
    await show({ c: { waiting: true } });
    // Too soon: meant for what was here before.
    fireEvent.click(await screen.findByRole("button", { name: /No, stop/ }));
    expect(sent("pressKey")).toHaveLength(0);
    fireEvent.click(await ready(/No, stop/));
    await waitFor(() => expect(sent("pressKey")).toHaveLength(1));
    expect(sent("pressKey")[0]).toEqual(["a", "pressKey", { channel: "shop", key: "3", screen: "h7" }]);
  });

  it("is shown anew after a refused answer", async () => {
    refuse.pressKey = { code: "remote_screen_changed", message: "x" };
    await show({ c: { waiting: true } });
    const button = await ready(/No, stop/);
    const before = sent("screen").length;
    fireEvent.click(button);
    await waitFor(() => expect(sent("screen").length).toBeGreaterThan(before));
    expect(fail).toHaveBeenCalled();
  });

  it("with unknown options offers plain keys, and Yes and No send nothing", async () => {
    lines = ["Update 3 packages?", "› patch only", "  cancel"];
    await show({ c: { waiting: true }, phone: true });
    await ready("Стрілка вниз");
    fireEvent.click(screen.getByRole("button", { name: "Так" }));
    fireEvent.click(screen.getByRole("button", { name: "Ні" }));
    await act(async () => {});
    expect(sent("pressKey")).toHaveLength(0);
    expect(toast).toHaveBeenCalledTimes(2);
  });

  it("can't be answered by a device that may only watch", async () => {
    await show({ c: { waiting: true }, s: { level: "view" } });
    await screen.findByText(/npm test/);
    expect(screen.queryByRole("button", { name: /Yes|No, stop|Esc/ })).toBeNull();
    expect(screen.queryByRole("textbox")).toBeNull();
  });
});

describe("a question with several answers", () => {
  /** An agent as Claude Code 2.1: numbers tick, Tab goes to "Submit", Enter there sends. */
  let ticked: Set<string>;
  let at: "1" | "submit";
  let changed: string;
  const drawn = () => [
    `Which parts${changed}?`,
    ...["Alpha", "Beta"].map(
      (l, i) => `${at === "1" && !i ? "❯" : " "} ${i + 1}. [${ticked.has(`${i + 1}`) ? "✔" : " "}] ${l}`,
    ),
    `${at === "submit" ? "❯" : " "}    Submit`,
    at === "1" ? "space to toggle" : "enter to confirm",
  ];
  const keys = () => sent("pressKey").map((c) => (c[2] as { key: string }).key);
  beforeEach(() => {
    [ticked, at, changed] = [new Set(), "1", ""];
    call.mockImplementation(async (_pc: string, op: string, a: { key: string; screen: string }) => {
      const now = drawn();
      if (op === "screen") return { cols: 80, rows: 24, cursor: null, lines: now, hash: now.join(), asks: true };
      if (op === "feed") return { supported: true, session: "s", stamp: "1", total: 0, start: 0, items: [] };
      if (op !== "pressKey") return {};
      if (a.screen !== now.join()) throw { code: "remote_screen_changed", message: "x" };
      if (a.key === "tab") at = "submit";
      if (/\d/.test(a.key)) ticked.add(a.key);
      return {};
    });
  });

  it("is ticked by the numbers, one right after another, and sent by its own button", async () => {
    await show({ c: { waiting: true }, phone: true });
    fireEvent.click(await ready(/Alpha/));
    await waitFor(() =>
      expect(screen.getByRole("button", { name: /Alpha/ }).getAttribute("aria-pressed")).toBe("true"),
    );
    fireEvent.click(await ready(/Beta/));
    await waitFor(() => expect(screen.getByRole("button", { name: /Beta/ }).getAttribute("aria-pressed")).toBe("true"));
    fireEvent.click(await ready("Підтвердити вибір"));
    await waitFor(() => expect(keys()).toEqual(["1", "2", "tab", "enter"]));
    expect(fail).not.toHaveBeenCalled();
  });

  it("isn't sent when another question came up on the way", async () => {
    await show({ c: { waiting: true }, phone: true });
    const button = await ready("Підтвердити вибір");
    changed = " to delete";
    const press = call.getMockImplementation()!;
    call.mockImplementation(async (pc, op, a) => (op === "pressKey" ? ((at = "submit"), {}) : press(pc, op, a)));
    fireEvent.click(button);
    await screen.findByText(/to delete/);
    await act(async () => {});
    expect(keys()).toEqual(["tab"]);
  });
});

describe("the conversation", () => {
  it("never loads a picture from an address the other computer sends", async () => {
    items = [{ kind: "person", text: "look", at: null, images: ["https://example.invalid/x.png"] }];
    const { container } = await show();
    await screen.findByText("look");
    expect(container.querySelector("img")).toBeNull();
    expect(sent("feedImage")).toHaveLength(0);
  });

  it("of a stopped agent offers to start it instead of a field", async () => {
    await show({ c: { running: false }, phone: true });
    expect(screen.getByRole("button", { name: "Почати" })).toBeTruthy();
    expect(screen.queryByRole("textbox")).toBeNull();
    expect(sent("screen")).toHaveLength(0);
  });
});

it("scrolling up brings the earlier part of the conversation by itself", async () => {
  const said = (text: string): FeedItem => ({ kind: "agent", text, at: null });
  call.mockImplementation(async (_pc, op, a: { before: number | null }) => {
    if (op !== "feed") return { lines: [], asks: false, hash: "h", cols: 80, rows: 24 };
    const page = { supported: true, session: "s", stamp: "1", total: 2 };
    return a.before === null
      ? { ...page, start: 1, items: [said("the end")] }
      : { ...page, start: 0, items: [said("the beginning")] };
  });
  const { container } = render(
    <RemoteChat station={station("a")} channel={channel("shop")} phone onTerminal={vi.fn()} onStart={vi.fn()} />,
  );
  await screen.findByText("the end");
  expect(screen.queryByText("the beginning")).toBeNull();
  const box = container.querySelector(".flow-chat-feed")!;
  vi.spyOn(box, "scrollHeight", "get").mockReturnValue(3000);
  vi.spyOn(box, "clientHeight", "get").mockReturnValue(500);
  fireEvent.scroll(box, { target: { scrollTop: 100 } });
  await screen.findByText("the beginning");
  expect(screen.getByText("the end")).toBeTruthy();
});
