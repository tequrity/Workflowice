import { fitSize } from "./images";

describe("fitSize", () => {
  it("does not upscale small photos", () => {
    expect(fitSize(800, 600, 1600)).toEqual({ w: 800, h: 600 });
  });
  it("downscales a large photo preserving the aspect ratio", () => {
    expect(fitSize(4000, 3000, 1600)).toEqual({ w: 1600, h: 1200 });
    expect(fitSize(1000, 5000, 1600)).toEqual({ w: 320, h: 1600 });
  });
});
