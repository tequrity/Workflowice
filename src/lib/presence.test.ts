import { beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.fn<(cmd: string, args?: unknown) => Promise<unknown>>();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (cmd: string, args?: unknown) => invoke(cmd, args) }));

import { uk } from "../i18n/uk";
import { confirmPresence, PRESENCE_TEXT } from "./presence";

beforeEach(() => {
  invoke.mockReset();
});

describe("confirming presence", () => {
  it("the page names only the computer: it gets neither what is signed nor the signature", async () => {
    invoke.mockResolvedValue("confirmed");
    await expect(confirmPresence("pc")).resolves.toEqual({ end: "confirmed" });
    expect(invoke.mock.calls).toEqual([["remote_presence", { computer: "pc" }]]);
  });

  it("an unreachable computer is an error of its own, not a refusal of the person", async () => {
    const error = { code: "remote_offline", message: "немає зв’язку" };
    invoke.mockRejectedValue(error);
    await expect(confirmPresence("pc")).resolves.toEqual({ end: "error", error });
  });

  it("every obstacle has a text of its own; a person who changed their mind isn't told anything", () => {
    const { confirmed, cancelled, ...rest } = PRESENCE_TEXT;
    expect([confirmed, cancelled]).toEqual([null, null]);
    const texts = Object.values(rest).map((k) => k && uk[k]);
    expect(texts.every(Boolean)).toBe(true);
    expect(new Set(texts).size).toBe(texts.length);
  });
});
