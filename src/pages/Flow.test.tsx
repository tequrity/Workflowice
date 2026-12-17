// Flow page: what the user sees in the header and under the channel's terminal. Terminal, metrics and git are stubbed,
// because only the page itself is tested here.
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { AgentStatus, FlowChannel } from "../api";

const app = {
  settings: {} as Record<string, unknown>,
  setSetting: vi.fn(async () => {}),
  fail: vi.fn(),
  helpOpen: false,
  setPage: vi.fn(),
  dark: false,
};
vi.mock("../state/app", () => ({ useApp: () => app }));

let channels: FlowChannel[] = [];
const flowStart = vi.fn<(id: number, cols: number, rows: number) => Promise<void>>();
const flowStop = vi.fn(async () => {});
let status: AgentStatus[] = [];
const flowText = vi.fn<(id: number) => Promise<string | null>>(async () => null);
const HISTORY = Array.from({ length: 200 }, (_, i) => `рядок ${i + 1}`).join("\n");
const flowDeleteChannel = vi.fn<(id: number) => Promise<void>>(async () => {});
vi.mock("../api", async (orig) => ({
  ...(await orig<typeof import("../api")>()),
  api: {
    flowChannels: vi.fn(async () => channels),
    flowAgents: vi.fn(async () => [
      { id: "claude", name: "Claude Code" },
      { id: "custom", name: "" },
    ]),
    flowAgentsStatus: vi.fn(async () => status),
    flowStart: (id: number, cols: number, rows: number) => flowStart(id, cols, rows),
    flowStop: () => flowStop(),
    flowDeleteChannel: (id: number) => flowDeleteChannel(id),
    flowText: (id: number) => flowText(id),
  },
}));
vi.mock("@tauri-apps/api/core", () => ({ isTauri: () => false }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("../layout/Shell", () => ({ TopBar: () => null }));
vi.mock("../components/FlowTerminal", () => ({
  FlowTerminal: () => <div data-testid="flow-terminal" />,
  focusTerminal: vi.fn(),
  guessSize: () => ({ cols: 80, rows: 24 }),
  pasteToTerminal: vi.fn(),
  pruneTerminals: vi.fn(),
  channelText: () => "екран термінала\nостанній рядок",
}));
vi.mock("../components/FlowMetrics", () => ({ FlowMetrics: () => null }));
vi.mock("../components/GitBadges", () => ({ GitDot: () => null, GitLine: () => null }));
vi.mock("../components/SessionDiff", () => ({ SessionDiff: () => <div>ПАНЕЛЬ ЗМІН</div> }));
vi.mock("../components/ChannelCosts", () => ({ ChannelCosts: () => <div>ПАНЕЛЬ ВИТРАТ</div> }));
vi.mock("../lib/gitStore", () => ({ useGit: () => 0, refreshGit: vi.fn(async () => {}) }));

const { default: Flow } = await import("./Flow");
const { pruneTerminals } = await import("../components/FlowTerminal");

const ch = (o: Partial<FlowChannel> = {}): FlowChannel =>
  ({
    id: 1,
    name: "Workflowice",
    dir: "/p/w",
    agent: "claude",
    command: "",
    position: 0,
    createdAt: 0,
    running: true,
    unread: false,
    waiting: false,
    exit: null,
    tmux: true,
    ...o,
  }) as FlowChannel;

beforeEach(() => {
  channels = [];
  status = [];
  flowStart.mockReset();
  flowStop.mockClear();
  flowDeleteChannel.mockClear();
  app.setPage.mockClear();
  sessionStorage.clear();
});

describe("Flow page", () => {
  it("entering Flow doesn't drop cached terminals until the channel list arrives", async () => {
    vi.mocked(pruneTerminals).mockClear();
    channels = [ch({ id: 7 })];
    render(<Flow />);
    await screen.findByTestId("flow-terminal");
    // Cleanup runs in a passive effect after the channel renders: under load it fires after the terminal already appeared.
    const calls = () => vi.mocked(pruneTerminals).mock.calls.map(([ids]) => ids);
    await waitFor(() => expect(calls()).toContainEqual([7]));
    expect(calls()).not.toContainEqual([]);
  });

  it("a plain terminal has no 'Commands' - the shell would run agent hints as commands", async () => {
    channels = [ch({ agent: "custom", command: "", name: "Термінал 1" })];
    render(<Flow />);
    await screen.findByTestId("flow-terminal");
    expect(screen.queryByRole("button", { name: /Команди/ })).toBeNull();
  });

  it("an agent channel has 'Commands'", async () => {
    channels = [ch()];
    render(<Flow />);
    expect(await screen.findByRole("button", { name: /Команди/ })).toBeTruthy();
  });

  it("agent failed to start: the reason is shown in the channel with a button to Agents settings", async () => {
    channels = [ch({ running: false })];
    flowStart.mockRejectedValue({
      code: "invalid",
      message: "Claude Code не встановлено. Встановіть його: «Налаштування → Агенти».",
    });
    render(<Flow />);
    fireEvent.click(await screen.findByRole("button", { name: "Почати" }));
    expect((await screen.findByRole("alert")).textContent).toContain("Claude Code не встановлено");
    fireEvent.click(screen.getByRole("button", { name: /Відкрити «Налаштування → Агенти»/ }));
    expect(sessionStorage.getItem("settingsTab")).toBe("agents");
    expect(app.setPage).toHaveBeenCalledWith("settings");
  });

  it("after 'Stop' it shows 'Stopped', not 'Process exited (code 0)'", async () => {
    channels = [ch()];
    const { rerender } = render(<Flow />);
    fireEvent.click(await screen.findByRole("button", { name: "Зупинити" }));
    channels = [ch({ running: false, exit: 0 })];
    await waitFor(() => expect(flowStop).toHaveBeenCalled());
    // The core reported an exit, so the page re-reads channels.
    await new Promise((r) => setTimeout(r, 350));
    rerender(<Flow />);
    expect((await screen.findByText(/Зупинено\. Натисніть/)).textContent).not.toMatch(/код 0/);
  });

  it("a running agent installer shows how long it has been running", async () => {
    channels = [ch({ agent: "custom", command: "irm x | iex", installingSince: Date.now() - 125_000 })];
    render(<Flow />);
    expect((await screen.findByText(/Встановлення триває/)).textContent).toMatch(/2:0[56]/);
  });

  it("a channel that installs nothing shows no installer time", async () => {
    channels = [ch()];
    render(<Flow />);
    await screen.findByTestId("flow-terminal");
    expect(screen.queryByText(/Встановлення триває/)).toBeNull();
  });

  it("Esc closes 'Changes'", async () => {
    channels = [ch()];
    render(<Flow />);
    fireEvent.click(await screen.findByRole("button", { name: /Зміни/ }));
    expect(screen.getByText("ПАНЕЛЬ ЗМІН")).toBeTruthy();
    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByText("ПАНЕЛЬ ЗМІН")).toBeNull();
    expect(screen.getByTestId("flow-terminal")).toBeTruthy();
  });

  it("the channel tooltip shows the full name", async () => {
    const long = "Дуже довга назва каналу, що не влазить у список ліворуч";
    channels = [ch({ name: long })];
    render(<Flow />);
    const row = await screen.findByText(long, { selector: ".flow-channel-name" });
    expect(row.closest(".flow-channel")?.getAttribute("title")).toContain(long);
  });

  it("'New channel': why 'Save' is disabled and that the agent isn't installed", async () => {
    status = [
      {
        id: "claude",
        name: "Claude Code",
        path: null,
        version: null,
        signedIn: null,
        hasKey: false,
        keyEnv: null,
        install: null,
        missing: null,
      },
    ];
    render(<Flow />);
    fireEvent.click(await screen.findByRole("button", { name: "Новий канал" }));
    expect(screen.getByText(/Без теки канал не зберегти/)).toBeTruthy();
    expect(await screen.findByRole("option", { name: "Claude Code — не встановлено" })).toBeTruthy();
    expect(screen.getByRole("status").textContent).toContain("Claude Code не встановлено");
  });

  it("a channel with something running closes only after confirmation", async () => {
    channels = [ch({ running: true })];
    render(<Flow />);
    fireEvent.click(await screen.findByRole("button", { name: "Закрити: Workflowice" }));
    expect(flowDeleteChannel).not.toHaveBeenCalled();
    const dlg = await screen.findByRole("dialog");
    expect(dlg.textContent).toContain("щось працює");
    fireEvent.click(within(dlg).getByRole("button", { name: "Зупинити й закрити" }));
    await waitFor(() => expect(flowDeleteChannel).toHaveBeenCalledWith(1));
  });

  it("a stopped channel closes immediately", async () => {
    channels = [ch({ running: false })];
    render(<Flow />);
    fireEvent.click(await screen.findByRole("button", { name: "Закрити: Workflowice" }));
    await waitFor(() => expect(flowDeleteChannel).toHaveBeenCalledWith(1));
  });

  // Selection in the terminal can't extend past the visible screen (the agent runs in tmux; the app's terminal holds
  // only the current screen), so "Channel text" shows the whole history as plain text.
  it("'Channel text' shows the agent's whole tmux history, 'Copy all' puts it on the clipboard", async () => {
    const writeText = vi.fn(async () => {});
    Object.assign(navigator, { clipboard: { writeText } });
    flowText.mockResolvedValueOnce(HISTORY);
    channels = [ch()];
    render(<Flow />);
    fireEvent.click(await screen.findByRole("button", { name: "Текст каналу" }));
    const dialog = await screen.findByRole("dialog");
    await waitFor(() => expect(within(dialog).getByTestId("channel-text").textContent).toBe(HISTORY));
    expect(flowText).toHaveBeenCalledWith(1);
    fireEvent.click(within(dialog).getByRole("button", { name: /Копіювати все/ }));
    expect(writeText).toHaveBeenCalledWith(HISTORY);
  });

  it("a channel without tmux takes the text from the app's own terminal", async () => {
    flowText.mockResolvedValueOnce(null);
    channels = [ch({ tmux: false })];
    render(<Flow />);
    fireEvent.click(await screen.findByRole("button", { name: "Текст каналу" }));
    const dialog = await screen.findByRole("dialog");
    await waitFor(() =>
      expect(within(dialog).getByTestId("channel-text").textContent).toBe("екран термінала\nостанній рядок"),
    );
  });
});
