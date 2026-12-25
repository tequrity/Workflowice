import { beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.fn<(cmd: string, args?: unknown, options?: unknown) => Promise<unknown>>();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown, options?: unknown) => invoke(cmd, args, options),
}));

import { remote, remoteHost } from "./remote";

beforeEach(() => {
  invoke.mockReset();
});

describe("another computer", () => {
  it("an operation goes under its name and the answer comes without its own", async () => {
    invoke.mockResolvedValue({ text: { part: { text: "a", next: null, hash: "h" } } });
    const r = await remote.call("pc", "readFile", { path: "a.md", offset: 0 });
    expect(invoke).toHaveBeenCalledWith(
      "remote_call",
      { computer: "pc", op: { readFile: { path: "a.md", offset: 0 } } },
      undefined,
    );
    expect(r.part.text).toBe("a");
  });

  it("a file goes as bytes with its name percent-encoded", async () => {
    invoke.mockResolvedValue("f1");
    const bytes = new Uint8Array([1, 2]);
    await expect(remote.upload("pc", "ch", "знімок.png", bytes)).resolves.toBe("f1");
    const headers = { "x-computer": "pc", "x-channel": "ch", "x-name": encodeURIComponent("знімок.png") };
    expect(invoke).toHaveBeenCalledWith("remote_upload", bytes, { headers });
  });
});

describe("this computer", () => {
  it("a device is let in by the number of its request", async () => {
    await remoteHost.approve("r1", "view");
    expect(invoke).toHaveBeenCalledWith("remote_host_approve", { request: "r1", level: "view" }, undefined);
  });
});
