// The own agent: Settings (start/stop and the two "without asking" switches) and the conversation in Flow (a request to
// change a file is answered with the user's decision; Enter sends, Shift+Enter does not).
import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { LocalConfig, LocalInfo } from "../api";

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
  localBusy: vi.fn(async () => ({ channels: [] as number[], asks: [] as unknown[] })),
  localSend: vi.fn(async () => {}),
  localAnswer: vi.fn(async () => {}),
  localTurnStop: vi.fn(async () => {}),
  localClear: vi.fn(async () => {}),
};
vi.mock("../api", async (orig) => ({ ...(await orig<typeof import("../api")>()), api }));
const { LocalAgentSettings } = await import("./LocalAgentSettings");
const { LocalAgentView, toolLine } = await import("./LocalAgentView");

const channel = {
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
      asks: [{ id: 3, channel: 7, ask: { type: "write", path: "a.py", diff: "-old\n+new", created: false } }],
    });
    render(<LocalAgentView channel={channel} onSettings={() => {}} />);
    expect(await screen.findByText(/хоче змінити a\.py/)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /^Дозволити$/ }));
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
    expect(api.localSend).toHaveBeenCalledWith(7, "Знайди TODO");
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
