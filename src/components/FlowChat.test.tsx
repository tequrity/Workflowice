import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { FeedItem, FlowChannel } from "../api";

const feed = vi.fn();
vi.mock("../api", async (orig) => ({
  ...(await orig<typeof import("../api")>()),
  api: { flowFeed: (...a: unknown[]) => feed(...a) },
}));
const typeIntoAgent = vi.fn(() => true);
const sendKeys = vi.fn();
let lines: string[] = [];
vi.mock("./FlowTerminal", () => ({
  typeIntoAgent: (...a: unknown[]) => typeIntoAgent(...(a as [])),
  sendKeys: (...a: unknown[]) => sendKeys(...a),
  screenLines: () => lines,
  keepForChannel: vi.fn(async () => '"/f/a.png" '),
}));
vi.mock("../state/app", () => ({ useApp: () => ({ fail: vi.fn() }) }));

const { FlowChat } = await import("./FlowChat");

const ch = (o: Partial<FlowChannel> = {}): FlowChannel =>
  ({ id: 1, name: "c", dir: "/p", agent: "claude", command: "", running: true, waiting: false, ...o }) as FlowChannel;
const answer = (items: FeedItem[]) => ({
  supported: true,
  session: "s",
  stamp: "1",
  total: items.length,
  start: 0,
  items,
});

beforeEach(() => {
  feed.mockReset();
  typeIntoAgent.mockClear();
  sendKeys.mockClear();
  lines = [];
});

describe("FlowChat", () => {
  it("shows the person's words, the answer and the agent's actions with a diff", async () => {
    feed.mockResolvedValue(
      answer([
        { kind: "person", text: "Fix the greeting", at: null, images: [] },
        {
          kind: "action",
          id: "t",
          tool: "edit",
          name: "Edit",
          detail: "hello.py",
          output: "ok",
          diff: "-print('helo')\n+print('hello')",
          failed: false,
          at: null,
        },
        { kind: "agent", text: "Fixed **the typo**.", at: null },
      ]),
    );
    render(<FlowChat channel={ch()} onTerminal={() => {}} />);
    expect(await screen.findByText("Fix the greeting")).toBeTruthy();
    expect(screen.getByText("hello.py")).toBeTruthy();
    expect(screen.getByText("+print('hello')")).toBeTruthy();
    expect(screen.getByText("the typo").tagName).toBe("STRONG");
  });

  it("Enter types the message into the agent, Shift+Enter starts a new line", async () => {
    feed.mockResolvedValue(answer([]));
    render(<FlowChat channel={ch()} onTerminal={() => {}} />);
    const box = await screen.findByRole("textbox");
    fireEvent.change(box, { target: { value: "hello" } });
    fireEvent.keyDown(box, { key: "Enter", shiftKey: true });
    expect(typeIntoAgent).not.toHaveBeenCalled();
    fireEvent.keyDown(box, { key: "Enter" });
    expect(typeIntoAgent).toHaveBeenCalledWith(1, "hello");
    expect((box as HTMLTextAreaElement).value).toBe("");
  });

  it("a stopped agent can't be written to", async () => {
    feed.mockResolvedValue(answer([]));
    render(<FlowChat channel={ch({ running: false })} onTerminal={() => {}} />);
    expect(((await screen.findByRole("textbox")) as HTMLTextAreaElement).disabled).toBe(true);
  });

  it("when the agent waits, its question is shown with keys that answer it", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    feed.mockResolvedValue(answer([]));
    lines = ["Do you want to run npm test?", "❯ 1. Yes", "  2. No", ""];
    render(<FlowChat channel={ch({ waiting: true })} onTerminal={() => {}} />);
    await act(async () => {
      vi.advanceTimersByTime(600);
    });
    const card = await screen.findByRole("alertdialog");
    expect(card.textContent).toContain("1. Yes");
    fireEvent.click(screen.getByRole("button", { name: "2" }));
    expect(sendKeys).toHaveBeenCalledWith(1, "2");
    vi.useRealTimers();
  });

  it("a session the app can't read sends the person to the terminal", async () => {
    feed.mockResolvedValue({ supported: false, session: null, stamp: null, total: 0, start: 0, items: null });
    render(<FlowChat channel={ch()} onTerminal={() => {}} />);
    expect(await screen.findByText(/не вдалося прочитати/)).toBeTruthy();
  });
});

it("shows what the terminal shows before the agent has recorded it", async () => {
  vi.useFakeTimers();
  try {
    feed.mockResolvedValue(answer([{ kind: "agent", text: "Starting the build.", at: null }]));
    lines = ["● Starting the build.", "● Halfway through the build", "────────", "❯ ", "────────"];
    render(<FlowChat channel={ch()} onTerminal={() => {}} />);
    await act(async () => void (await vi.advanceTimersByTimeAsync(2000)));
    expect(screen.getByTestId("chat-live").textContent).toBe("● Halfway through the build");
  } finally {
    vi.useRealTimers();
  }
});
