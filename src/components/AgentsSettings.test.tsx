// "Settings → Agents": running Claude Code without permission prompts is an explicit choice with a visible warning.
import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const setSetting = vi.fn<(k: string, v: unknown) => Promise<void>>(async () => {});
const app = { settings: {} as Record<string, unknown>, setSetting, fail: vi.fn() };
const agent = (id: string, name: string) => ({
  id,
  name,
  path: null,
  version: null,
  signedIn: null,
  hasKey: false,
  keyEnv: null,
  install: null,
  missing: null,
});
vi.mock("../state/app", () => ({ useApp: () => app }));
vi.mock("../api", async (orig) => ({
  ...(await orig<typeof import("../api")>()),
  api: { flowAgentsStatus: async () => [agent("claude", "Claude Code"), agent("codex", "Codex")] },
}));
const { AgentsSettings } = await import("./AgentsSettings");

const show = async () => {
  render(<AgentsSettings />);
  return (await screen.findByRole("checkbox")) as HTMLInputElement;
};
beforeEach(() => {
  setSetting.mockClear();
  app.settings = {};
});

describe("Claude Code without permission prompts", () => {
  it("is off until chosen, and the warning is visible before turning it on", async () => {
    const box = await show();
    expect(box.checked).toBe(false);
    expect(box.closest(".agent-card")!.textContent).toContain("Claude Code");
    expect(box.closest("label")!.textContent).toMatch(/Увага.*будь-які команди/);
    fireEvent.click(box);
    expect(setSetting).toHaveBeenCalledWith("flowClaudeSkipPermissions", true);
  });

  it("a profile that has it on can turn it off", async () => {
    app.settings = { flowClaudeSkipPermissions: true };
    const box = await show();
    expect(box.checked).toBe(true);
    fireEvent.click(box);
    expect(setSetting).toHaveBeenCalledWith("flowClaudeSkipPermissions", false);
  });
});
