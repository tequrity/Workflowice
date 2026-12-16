import { describe, expect, it, vi } from "vitest";
import { attachGpuRenderer, type GpuAddon } from "./gpuTerm";

function fakeAddon() {
  let lost: () => void = () => {};
  const a = {
    dispose: vi.fn(),
    onContextLoss: (f: () => void) => {
      lost = f;
      return { dispose: () => {} };
    },
  };
  return { a: a as unknown as GpuAddon, lose: () => lost(), dispose: a.dispose };
}

describe("GPU (WebGL) terminal rendering", () => {
  it("attaches to the terminal when WebGL is available", () => {
    const { a } = fakeAddon();
    const load = vi.fn();
    expect(attachGpuRenderer({ loadAddon: load }, () => a)).toBe(true);
    expect(load).toHaveBeenCalledWith(a);
  });

  it("without WebGL the terminal stays on the regular renderer and doesn't crash", () => {
    const load = vi.fn(() => {
      throw new Error("WebGL2 unavailable");
    });
    expect(attachGpuRenderer({ loadAddon: load }, () => fakeAddon().a)).toBe(false);
  });

  it("losing the GPU context restores the regular renderer instead of a blank terminal", () => {
    const f = fakeAddon();
    const back = vi.fn();
    attachGpuRenderer({ loadAddon: vi.fn() }, () => f.a, back);
    f.lose();
    expect(f.dispose).toHaveBeenCalled();
    expect(back).toHaveBeenCalled(); // the data-gpu marker doesn't lie after context loss
  });
});
