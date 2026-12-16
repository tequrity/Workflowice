import { describe, expect, it } from "vitest";
import { AVATAR_SIDE, avatarMime, clampZoom, outputSide, squareArea, ZOOM_MAX, ZOOM_MIN } from "./avatarCrop";

describe("profile photo crop: area", () => {
  it("square within the image, same center", () => {
    expect(squareArea({ x: 100.2, y: 50.1, width: 300.3, height: 300.3 }, 1000, 800)).toEqual({
      x: 100,
      y: 50,
      width: 300,
      height: 300,
    });
  });
  it("a not-quite-square area becomes a square by its shorter side", () => {
    expect(squareArea({ x: 0, y: 0, width: 400, height: 380 }, 1000, 800)).toEqual({
      x: 10,
      y: 0,
      width: 380,
      height: 380,
    });
  });
  it("an area half a pixel past the edge is clamped to the edge", () => {
    expect(squareArea({ x: -0.5, y: 199.6, width: 600.6, height: 600.6 }, 600, 800)).toEqual({
      x: 0,
      y: 200,
      width: 600,
      height: 600,
    });
    expect(squareArea({ x: 420, y: 0, width: 600, height: 600 }, 1000, 600)).toEqual({
      x: 400,
      y: 0,
      width: 600,
      height: 600,
    });
  });
  it("side is no larger than the image's shorter side and no smaller than 1", () => {
    expect(squareArea({ x: 0, y: 0, width: 5000, height: 5000 }, 300, 200).width).toBe(200);
    expect(squareArea({ x: 0, y: 0, width: 0.2, height: 0.2 }, 300, 200).width).toBe(1);
  });
});

describe("profile photo crop: size and format", () => {
  it("saved photo is at most AVATAR_SIDE and does not upscale a small image", () => {
    expect(AVATAR_SIDE).toBe(256);
    expect(outputSide({ x: 0, y: 0, width: 3000, height: 3000 })).toBe(256);
    expect(outputSide({ x: 0, y: 0, width: 120, height: 120 })).toBe(120);
  });
  it("transparent formats become PNG, the rest JPEG", () => {
    expect(avatarMime("image/png")).toBe("image/png");
    expect(avatarMime("image/webp")).toBe("image/png");
    expect(avatarMime("image/jpeg")).toBe("image/jpeg");
    expect(avatarMime("image/heic")).toBe("image/jpeg");
    expect(avatarMime("")).toBe("image/jpeg");
  });
  it("zoom within 1–4, rounded to hundredths", () => {
    expect(clampZoom(0.3)).toBe(ZOOM_MIN);
    expect(clampZoom(9)).toBe(ZOOM_MAX);
    expect(clampZoom(1.23456)).toBe(1.23);
    expect(clampZoom(Number.NaN)).toBe(ZOOM_MIN);
  });
});
