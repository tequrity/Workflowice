import { afterEach, describe, expect, it, vi } from "vitest";

type Call = { cmd: string; args: unknown; headers: Record<string, string> };
const calls: Call[] = [];
let failOn: string | undefined;

// Mock invoke itself rather than use mockIPC: mockIPC drops the headers, and those are exactly what is checked here.
vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(async (cmd: string, args: unknown, options?: { headers?: Record<string, string> }) => {
    calls.push({ cmd, args, headers: options?.headers ?? {} });
    if (cmd === failOn) throw new Error("boom");
    return cmd === "upload_chunk" ? 0 : "ok";
  }),
}));

import { CHUNK, sendBytes, toBase64 } from "./bytes";

function record(fail?: string): Call[] {
  calls.length = 0;
  failOn = fail;
  return calls;
}

afterEach(() => {
  calls.length = 0;
  failOn = undefined;
});

describe("file bytes to the core", () => {
  it("base64 matches the reference", async () => {
    expect(await toBase64(new Uint8Array([1, 2, 255]))).toBe("AQL/");
    expect(await toBase64(new Uint8Array([]))).toBe("");
  });

  it("on desktop, raw bytes and headers as is", async () => {
    const calls = record();
    await sendBytes("attachment_put", new Uint8Array([1, 2, 3]), { "x-name": "a" }, false);
    expect(calls).toHaveLength(1);
    expect(calls[0].args).toBeInstanceOf(Uint8Array);
    expect(calls[0].headers["x-name"]).toBe("a");
  });

  it("on Android a small file goes in one call as base64, not as an array of numbers", async () => {
    const calls = record();
    await sendBytes("attachment_put", new Uint8Array([1, 2, 255]), { "x-name": "a" }, true);
    expect(calls).toHaveLength(1);
    expect(calls[0].args).toEqual({ b64: "AQL/" });
    expect(calls[0].headers["x-name"]).toBe("a");
  });

  it("on Android a large file goes in ordered chunks, then the command with x-upload", async () => {
    const calls = record();
    const bytes = new Uint8Array(CHUNK * 2 + 10);
    await sendBytes("note_media_put", bytes, { "x-note": "n" }, true);
    const chunks = calls
      .filter((c) => c.cmd === "upload_chunk")
      .map((c) => c.args as { id: string; offset: number; data: string });
    expect(chunks.map((c) => c.offset)).toEqual([0, CHUNK, CHUNK * 2]);
    expect(new Set(chunks.map((c) => c.id)).size).toBe(1);
    const last = calls[calls.length - 1];
    expect(last.cmd).toBe("note_media_put");
    expect(last.headers["x-upload"]).toBe(chunks[0].id);
    expect(last.headers["x-note"]).toBe("n");
  });

  it("failure midway cancels the unfinished upload and rethrows the error", async () => {
    const calls = record("upload_chunk");
    await expect(sendBytes("attachment_put", new Uint8Array(CHUNK + 1), {}, true)).rejects.toThrow("boom");
    expect(calls.filter((c) => c.cmd === "upload_cancel")).toHaveLength(1);
    expect(calls.some((c) => c.cmd === "attachment_put")).toBe(false);
  });
});
