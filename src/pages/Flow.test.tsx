// Flow page: what the user sees in the header and under the channel's terminal. Terminal, metrics and git are stubbed,
// because only the page itself is tested here.
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { setViewOf } from "../lib/flowChat";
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
const flowStart = vi.fn<(id: number, cols: number, rows: number, from?: unknown) => Promise<void>>();
const flowSessions = vi.fn(async () => ({
  supported: true,
  sessions: [
    { id: "s-new", title: "Темна тема", started: 1, updated: 2, bytes: 2048 },
    { id: "s-old", title: "Полагодь вхід", started: 1, updated: 1, bytes: 1024 },
  ],
  contextTokens: 1000 as number | null,
}));
const flowStop = vi.fn(async () => {});
let status: AgentStatus[] = [];
const flowText = vi.fn<(id: number) => Promise<string | null>>(async () => null);
const HISTORY = Array.from({ length: 200 }, (_, i) => `рядок ${i + 1}`).join("\n");
const flowDeleteChannel = vi.fn<(id: number) => Promise<void>>(async () => {});
const flowRenameChannel = vi.fn<(id: number, name: string) => Promise<FlowChannel>>(async () => ch());
const flowEditChannel = vi.fn<(...a: unknown[]) => Promise<FlowChannel>>(async () => ch());
let tauri = false;
const heard = new Map<string, (e: { payload: unknown }) => void>();
vi.mock("../api", async (orig) => ({
  ...(await orig<typeof import("../api")>()),
  api: {
    flowChannels: vi.fn(async () => channels),
    flowAgents: vi.fn(async () => [
      { id: "claude", name: "Claude Code" },
      { id: "custom", name: "" },
    ]),
    flowAgentsStatus: vi.fn(async () => status),
    flowStart: (id: number, cols: number, rows: number, from?: unknown) => flowStart(id, cols, rows, from),
    flowSessions: () => flowSessions(),
    flowStop: () => flowStop(),
    flowDeleteChannel: (id: number) => flowDeleteChannel(id),
    flowText: (id: number) => flowText(id),
    flowRenameChannel: (id: number, name: string) => flowRenameChannel(id, name),
    flowEditChannel: (...a: unknown[]) => flowEditChannel(...a),
  },
}));
vi.mock("@tauri-apps/api/core", () => ({ isTauri: () => tauri }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, f: (e: { payload: unknown }) => void) => {
    heard.set(name, f);
    return () => {};
  }),
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("@tauri-apps/plugin-opener", () => ({ revealItemInDir: vi.fn() }));
vi.mock("../layout/Shell", () => ({ TopBar: () => null }));
vi.mock("../components/FlowTerminal", () => ({
  FlowTerminal: () => <div data-testid="flow-terminal" />,
  focusTerminal: vi.fn(),
  guessSize: () => ({ cols: 80, rows: 24 }),
  pasteToTerminal: vi.fn(),
  pruneTerminals: vi.fn(),
  onFileError: () => () => {},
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
    uid: "u1",
    revision: 4,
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
  localStorage.removeItem("flowView");
  channels = [];
  status = [];
  flowStart.mockReset();
  flowStop.mockClear();
  flowDeleteChannel.mockClear();
  app.setPage.mockClear();
  sessionStorage.clear();
});

describe("Flow page", () => {
  it("a channel created, renamed or deleted elsewhere shows up by itself", async () => {
    tauri = true;
    try {
      channels = [ch()];
      render(<Flow />);
      await screen.findAllByText("Workflowice");
      channels = [ch({ name: "З телефону" })];
      heard.get("channels-changed")!({ payload: { change: "renamed", id: 1, uid: "u1" } });
      expect((await screen.findAllByText("З телефону")).length).toBeGreaterThan(0);
    } finally {
      tauri = false;
    }
  });

  it("saving the channel settings names the revision that was opened", async () => {
    channels = [ch()];
    render(<Flow />);
    fireEvent.doubleClick(await screen.findByText("Workflowice", { selector: ".flow-channel-name" }));
    const dialog = await screen.findByRole("dialog");
    fireEvent.click(within(dialog).getByRole("button", { name: "Зберегти" }));
    await waitFor(() => expect(flowEditChannel).toHaveBeenCalledWith(1, 4, "Workflowice", "/p/w", "claude", ""));
  });

  it("renaming sends the name only, so it can't undo an edit made elsewhere", async () => {
    channels = [ch()];
    render(<Flow />);
    fireEvent.contextMenu(await screen.findByText("Workflowice", { selector: ".flow-channel-name" }));
    fireEvent.click(await screen.findByText("Перейменувати"));
    const dialog = await screen.findByRole("dialog");
    fireEvent.change(within(dialog).getByRole("textbox"), { target: { value: "Нова" } });
    fireEvent.submit(within(dialog).getByRole("textbox"));
    await waitFor(() => expect(flowRenameChannel).toHaveBeenCalledWith(1, "Нова"));
  });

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

  it("'New session' on a working agent asks first, then restarts it without continuing", async () => {
    channels = [ch({ running: true, waiting: false })];
    render(<Flow />);
    fireEvent.click(await screen.findByRole("button", { name: "Дії з каналом: Workflowice" }));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Нова сесія" }));
    const dlg = await screen.findByRole("dialog");
    expect(dlg.textContent).toContain("Агент зараз працює");
    expect(flowStop).not.toHaveBeenCalled();
    channels = [ch({ running: false })];
    fireEvent.click(within(dlg).getByRole("button", { name: "Нова сесія" }));
    await waitFor(() => expect(flowStart).toHaveBeenCalledWith(1, 80, 24, { kind: "new" }));
    expect(flowStop).toHaveBeenCalled();
  });

  it("'New session' on a stopped channel starts it clean right away", async () => {
    channels = [ch({ running: false, exit: 0 })];
    render(<Flow />);
    fireEvent.click(await screen.findByRole("button", { name: "Дії з каналом: Workflowice" }));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Нова сесія" }));
    await waitFor(() => expect(flowStart).toHaveBeenCalledWith(1, 80, 24, { kind: "new" }));
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("'Resume a session…' lists the folder's sessions and starts the chosen one", async () => {
    channels = [ch({ running: false, exit: 0 })];
    render(<Flow />);
    fireEvent.click(await screen.findByRole("button", { name: "Дії з каналом: Workflowice" }));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Відновити сесію…" }));
    const dlg = await screen.findByRole("dialog");
    fireEvent.click(await within(dlg).findByText("Полагодь вхід"));
    await waitFor(() => expect(flowStart).toHaveBeenCalledWith(1, 80, 24, { kind: "session", id: "s-old" }));
  });

  it("a plain terminal's menu has no agent session items", async () => {
    channels = [ch({ agent: "custom", command: "" })];
    render(<Flow />);
    fireEvent.click(await screen.findByRole("button", { name: "Дії з каналом: Workflowice" }));
    await screen.findByRole("menuitem", { name: "Відкрити теку проєкту" });
    expect(screen.queryByRole("menuitem", { name: "Нова сесія" })).toBeNull();
    expect(screen.queryByRole("menuitem", { name: "Експортувати розмову…" })).toBeNull();
  });

  it("a long conversation gets a quiet hint with 'New session'", async () => {
    flowSessions.mockResolvedValueOnce({
      supported: true,
      sessions: [{ id: "s-big", title: "x", started: 1, updated: 2, bytes: 1 }],
      contextTokens: 150_000,
    });
    channels = [ch({ running: true })];
    render(<Flow />);
    const hint = await screen.findByText(/Розмова вже довга/);
    expect(
      within(hint.closest("[role=status]") as HTMLElement).getByRole("button", { name: /Нова сесія/ }),
    ).toBeTruthy();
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
    setViewOf(ch().id, "terminal"); // the chat shows the conversation itself, without this button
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
    setViewOf(ch().id, "terminal"); // the chat shows the conversation itself, without this button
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
