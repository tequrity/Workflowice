import { describe, expect, it, vi } from "vitest";
import { MAX_SCALE, rasterSize, rasterizeAll } from "./artRaster";
import { winterArtSources } from "./winterArt";

describe("background artwork rasterization", () => {
  it("a sharp picture is no smaller than its own size or the screen at its pixel density", () => {
    expect(rasterSize({ w: 1600, h: 1000 }, { w: 1440, h: 900 }, 1)).toEqual([1600, 1000]);
    expect(rasterSize({ w: 1600, h: 1000 }, { w: 1920, h: 1080 }, 2)).toEqual([3840, 2400]);
    expect(rasterSize({ w: 420, h: 900 }, { w: 390, h: 844 }, 2)).toEqual([788, 1688]);
  });

  it("the raster is capped at MAX_SCALE: 4K and 8K screens produce the same image", () => {
    const [w] = rasterSize({ w: 1600, h: 1000 }, { w: 7680, h: 4320 }, 2);
    expect(w).toBe(1600 * MAX_SCALE);
  });

  it("a blurred picture is half size regardless of the screen", () => {
    expect(rasterSize({ w: 1600, h: 1000, soft: true }, { w: 3840, h: 2160 }, 2)).toEqual([800, 500]);
  });

  it("all pictures ready: one URL per variable", async () => {
    const make = vi.fn(async (_svg: string, w: number, h: number) => `blob:${w}x${h}`);
    const urls = await rasterizeAll(winterArtSources("fog", "dark").desk, { w: 1440, h: 900 }, 1, () => true, make);
    expect(urls).toEqual({
      "--wf-bg": "blob:1600x1000",
      "--wf-near": "blob:1600x1000",
      "--wf-soft": "blob:800x500",
      "--wf-mist": "blob:1000x110",
    });
  });

  it("mood changed mid-rasterization: the result is discarded and ready URLs are released", async () => {
    const revoke = vi.fn();
    const orig = URL.revokeObjectURL;
    URL.revokeObjectURL = revoke;
    let n = 0;
    const urls = await rasterizeAll(
      winterArtSources("fog", "dark").desk,
      { w: 1440, h: 900 },
      1,
      () => n < 2,
      async () => `blob:${++n}`,
    );
    URL.revokeObjectURL = orig;
    expect(urls).toBeNull();
    expect(revoke.mock.calls.map(([u]) => u).sort()).toEqual(["blob:1", "blob:2"]);
  });

  it("engine cannot rasterize: `null`, SVG stays", async () => {
    expect(
      await rasterizeAll(
        winterArtSources("dusk", "light").phone,
        { w: 390, h: 844 },
        3,
        () => true,
        async () => null,
      ),
    ).toBeNull();
  });
});
