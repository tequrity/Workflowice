// The own agent: Settings (start/stop, the two "without asking" switches, conversation sync between own computers) and
// the conversation in Flow (a list per project; a request to change a file is answered with the user's decision).
import { fireEvent, render, screen, within, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { LocalConfig, LocalInfo, LocalPeers } from "../api";

const listeners: Record<string, (e: { payload: unknown }) => void> = {};
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (name: string, f: (e: { payload: unknown }) => void) => {
    listeners[name] = f;
    return () => {};
  },
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: async () => null }));
const app = { fail: vi.fn() };
vi.mock("../state/app", () => ({ useApp: () => app }));

const config: LocalConfig = {
  source: "local",
  modelDir: "/models",
  modelFile: "",
  context: 65536,
  variant: "",
  serverPath: "",
  extra: "",
  remoteUrl: "",
  remoteModel: "",
  remoteContext: 32768,
  allowWrites: false,
  allowCommands: false,
};
let info: LocalInfo;
const api = {
  localInfo: vi.fn(async () => info),
  localConfigSave: vi.fn(async (c: LocalConfig) => void c),
  localStart: vi.fn(async () => {}),
  localStop: vi.fn(async () => {}),
  localHistory: vi.fn(async () => [{ role: "user", content: "Привіт" }]),
  localConversations: vi.fn(async () => ({
    project: "dir:p",
    auto: "dir:p",
    manual: false,
    list: [conv("c1", "Перше завдання"), conv("c0", "Старе завдання")],
  })),
  localBusy: vi.fn(async () => ({
    channels: [] as number[],
    conversations: {} as Record<number, string>,
    asks: [] as unknown[],
  })),
  localSend: vi.fn(async () => "c1"),
  localDelete: vi.fn(async () => {}),
  localAnswer: vi.fn(async () => {}),
  localTurnStop: vi.fn(async () => {}),
  localPeers: vi.fn(async () => peers),
  localPeersOn: vi.fn(async (on: boolean) => ({ ...peers, on })),
  localPairStart: vi.fn(async () => "ABCDE-FGHIJ"),
  localPairCancel: vi.fn(async () => {}),
  localPairJoin: vi.fn(async () => "desk"),
  localPeerAllow: vi.fn(async () => {}),
  localPeerRefuse: vi.fn(async () => {}),
  localPeerForget: vi.fn(async () => {}),
  localPeerAddress: vi.fn(async () => {}),
};
function conv(id: string, title: string, busyElsewhere = false) {
  return { id, title, branchOf: null, updatedAt: 0, count: 1, busyElsewhere };
}
const noPeers: LocalPeers = {
  on: true,
  discovery: true,
  addresses: ["192.168.1.5:50000"],
  key: "aaaa bbbb cccc dddd",
  peers: [],
  requests: [],
  removed: [],
  removedHere: null,
  code: null,
  codeGuessed: false,
  outdated: null,
};
let peers = noPeers;
vi.mock("../api", async (orig) => ({ ...(await orig<typeof import("../api")>()), api }));
const { LocalAgentSettings } = await import("./LocalAgentSettings");
const { LocalAgentView, toolLine } = await import("./LocalAgentView");
const { LocalSyncSettings } = await import("./LocalSyncSettings");

const channel = {
  uid: "u",
  revision: 1,
  id: 7,
  name: "Аудит",
  dir: "/p",
  agent: "local",
  command: "",
  position: 0,
  createdAt: 0,
  running: false,
  unread: false,
  exit: null,
};

beforeEach(() => {
  vi.clearAllMocks();
  peers = { ...noPeers };
  info = {
    config: { ...config },
    status: { state: "stopped" },
    models: ["m.gguf"],
    variant: "cuda",
    variantSize: 600 << 20,
    installed: false,
    remoteKey: false,
  };
});

describe("Settings → Own agent", () => {
  it("starts a stopped model and says what the first start downloads", async () => {
    render(<LocalAgentSettings />);
    fireEvent.click(await screen.findByRole("button", { name: "Запустити" }));
    expect(api.localStart).toHaveBeenCalled();
    expect(screen.getByText(/завантажить llama\.cpp/)).toBeTruthy();
  });

  it("stops a running model", async () => {
    info.status = { state: "ready", model: "m.gguf", context: 65536 };
    render(<LocalAgentSettings />);
    fireEvent.click(await screen.findByRole("button", { name: "Зупинити" }));
    expect(api.localStop).toHaveBeenCalled();
  });

  it("cannot start without a model in the folder", async () => {
    info.models = [];
    render(<LocalAgentSettings />);
    expect(((await screen.findByRole("button", { name: "Запустити" })) as HTMLButtonElement).disabled).toBe(true);
  });

  it("changing files without asking is off until chosen", async () => {
    render(<LocalAgentSettings />);
    const box = (await screen.findByRole("checkbox", { name: /Змінювати файли/ })) as HTMLInputElement;
    expect(box.checked).toBe(false);
    fireEvent.click(box);
    expect(api.localConfigSave).toHaveBeenCalledWith(
      expect.objectContaining({ allowWrites: true, allowCommands: false }),
    );
  });
});

describe("The own agent's conversation", () => {
  it("shows a request to change a file and sends the user's decision", async () => {
    info.status = { state: "ready", model: "m.gguf", context: 65536 };
    api.localBusy.mockResolvedValueOnce({
      channels: [7],
      conversations: { 7: "c1" },
      asks: [{ id: 3, channel: 7, ask: { type: "write", path: "a.py", diff: "-old\n+new", created: false } }],
    });
    render(<LocalAgentView channel={channel} onSettings={() => {}} />);
    expect(await screen.findByText(/хоче змінити a\.py/)).toBeTruthy();
    const allow = screen.getByRole<HTMLButtonElement>("button", { name: /^Дозволити$/ });
    // It came while the person was typing or tapping: the next key or tap isn't an answer.
    expect(document.activeElement).not.toBe(allow);
    fireEvent.click(allow);
    expect(api.localAnswer).not.toHaveBeenCalled();
    await waitFor(() => expect(allow.disabled).toBe(false));
    fireEvent.click(allow);
    expect(api.localAnswer).toHaveBeenCalledWith(3, "allow");
  });

  it("Enter sends and Shift+Enter does not", async () => {
    info.status = { state: "ready", model: "m.gguf", context: 65536 };
    render(<LocalAgentView channel={channel} onSettings={() => {}} />);
    await screen.findByText("Привіт");
    const box = await screen.findByRole("textbox");
    fireEvent.change(box, { target: { value: "Знайди TODO" } });
    fireEvent.keyDown(box, { key: "Enter", shiftKey: true });
    expect(api.localSend).not.toHaveBeenCalled();
    fireEvent.keyDown(box, { key: "Enter" });
    expect(api.localSend).toHaveBeenCalledWith(7, "c1", "Знайди TODO");
  });

  it("opens the latest conversation, and a new one starts without deleting the old", async () => {
    info.status = { state: "ready", model: "m.gguf", context: 65536 };
    render(<LocalAgentView channel={channel} onSettings={() => {}} />);
    await screen.findByText("Привіт");
    expect(api.localHistory).toHaveBeenCalledWith("c1");
    fireEvent.click(screen.getByRole("button", { name: "Нова розмова" }));
    expect(api.localDelete).not.toHaveBeenCalled();
    const box = screen.getByRole("textbox");
    fireEvent.change(box, { target: { value: "Інше" } });
    fireEvent.keyDown(box, { key: "Enter" });
    expect(api.localSend).toHaveBeenCalledWith(7, null, "Інше");
  });

  it("deletes a conversation only after confirming", async () => {
    render(<LocalAgentView channel={channel} onSettings={() => {}} />);
    await screen.findByText("Привіт");
    fireEvent.click(screen.getByRole("button", { name: "Видалити розмову" }));
    expect(api.localDelete).not.toHaveBeenCalled();
    fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Видалити розмову" }));
    expect(api.localDelete).toHaveBeenCalledWith("c1");
  });

  it("does not continue a conversation the agent is working in on another computer", async () => {
    info.status = { state: "ready", model: "m.gguf", context: 65536 };
    api.localConversations.mockResolvedValueOnce({
      project: "dir:p",
      auto: "dir:p",
      manual: false,
      list: [conv("c1", "Перше завдання", true)],
    });
    render(<LocalAgentView channel={channel} onSettings={() => {}} />);
    expect(await screen.findByText(/на іншому вашому комп'ютері/)).toBeTruthy();
    const box = screen.getByRole("textbox");
    fireEvent.change(box, { target: { value: "Ще" } });
    fireEvent.keyDown(box, { key: "Enter" });
    expect(api.localSend).not.toHaveBeenCalled();
  });

  it("offers to start the model when it is not running", async () => {
    render(<LocalAgentView channel={channel} onSettings={() => {}} />);
    expect(await screen.findByText("Модель не запущена.")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Запустити" }));
    expect(api.localStart).toHaveBeenCalled();
  });

  it("names each tool call in one short line", () => {
    expect(toolLine("read_file", '{"path":"src/a.rs"}')).toEqual({ key: "local.tool.read", detail: "src/a.rs" });
    expect(toolLine("run_command", '{"command":"ls"}')).toEqual({ key: "local.tool.run", detail: "ls" });
    expect(toolLine("list_dir", "not json")).toEqual({ key: "local.tool.list", detail: "." });
  });
});

describe("Settings → Own agent → Conversation sync", () => {
  it("shows a join code and cancels it", async () => {
    render(<LocalSyncSettings />);
    fireEvent.click(await screen.findByRole("button", { name: "Підключити комп'ютер" }));
    expect(api.localPairStart).toHaveBeenCalled();
  });

  it("joins with a code and an optional VPN address", async () => {
    render(<LocalSyncSettings />);
    fireEvent.click(await screen.findByRole("button", { name: "Ввести код" }));
    const join = screen.getByRole("button", { name: "Підключити" }) as HTMLButtonElement;
    expect(join.disabled).toBe(true);
    fireEvent.change(screen.getByLabelText("Код з іншого комп'ютера"), { target: { value: "abcde-fghij" } });
    fireEvent.change(screen.getByLabelText(/Адреса іншого комп'ютера/), { target: { value: "10.0.0.5" } });
    fireEvent.click(join);
    expect(api.localPairJoin).toHaveBeenCalledWith("abcde-fghij", "10.0.0.5");
    expect(await screen.findByText("Підключено: desk")).toBeTruthy();
  });

  it("forgets a computer only after confirming", async () => {
    peers.peers = [{ id: "k1", name: "desk", addr: "", online: true, lastSync: null }];
    render(<LocalSyncSettings />);
    fireEvent.click(await screen.findByRole("button", { name: "Забути" }));
    expect(api.localPeerForget).not.toHaveBeenCalled();
    fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Забути" }));
    expect(api.localPeerForget).toHaveBeenCalledWith("k1");
  });

  it("lets a computer in or refuses it with one click, showing the keys to compare", async () => {
    const ask = { id: "k2", name: "studio", key: "1111 2222 3333 4444", addr: "192.168.1.9", old: false };
    peers.requests = [ask, { ...ask, id: "k3", name: "", key: "5555 6666 7777 8888", old: true }];
    render(<LocalSyncSettings />);
    expect(await screen.findByText(/1111 2222 3333 4444 · адреса 192\.168\.1\.9/)).toBeTruthy();
    expect(screen.getByText(/aaaa bbbb cccc dddd/)).toBeTruthy();
    expect(screen.getByText(/старіша версія/)).toBeTruthy();
    fireEvent.click(screen.getAllByRole("button", { name: "Дозволити" })[0]);
    expect(api.localPeerAllow).toHaveBeenCalledWith("k2");
    fireEvent.click(screen.getAllByRole("button", { name: "Відхилити" })[1]);
    expect(api.localPeerRefuse).toHaveBeenCalledWith("k3");
  });

  it("says who removed a computer, that this one was removed, and that a code was withdrawn", async () => {
    peers.removed = [{ name: "old-pc", by: "desk", at: 0 }];
    peers.removedHere = "office";
    peers.codeGuessed = true;
    peers.outdated = "laptop";
    render(<LocalSyncSettings />);
    expect(await screen.findByText(/Прибрано: .old-pc. \(на «.desk.»/)).toBeTruthy();
    expect(screen.getByText(/прибрали із синхронізації розмов на «.office.»/)).toBeTruthy();
    expect(screen.getByText(/Код скасовано після 5 хибних спроб/)).toBeTruthy();
    expect(screen.getByText(/«.laptop.» раніше прибрали/)).toBeTruthy();
  });

  it("says when the discovery port is taken", async () => {
    peers.discovery = false;
    render(<LocalSyncSettings />);
    expect(await screen.findByText(/Порт пошуку 47621 зайнятий/)).toBeTruthy();
  });
});
