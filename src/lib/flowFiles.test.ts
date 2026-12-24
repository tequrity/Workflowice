import { describe, expect, it, vi } from "vitest";
import { filesOf, frameTimes, keepFiles, nameFor, promptText } from "./flowFiles";

describe("files pasted into a channel", () => {
  it("takes files from a drop and pictures from a paste", () => {
    const f = new File(["x"], "a.html", { type: "text/html" });
    expect(filesOf({ files: [f], items: [] } as unknown as DataTransfer)).toEqual([f]);
    const shot = new File(["p"], "image.png", { type: "image/png" });
    const items = [{ kind: "string" }, { kind: "file", getAsFile: () => shot }];
    expect(filesOf({ files: [], items } as unknown as DataTransfer)).toEqual([shot]);
    expect(filesOf(null)).toEqual([]);
  });

  it("gives a clipboard picture a dated name and keeps real names", () => {
    const at = new Date(2026, 11, 24, 9, 5, 7);
    expect(nameFor({ name: "image.png", type: "image/png" }, at)).toBe("pasted 2026-12-24 09-05-07.png");
    expect(nameFor({ name: "", type: "image/jpeg" }, at)).toBe("pasted 2026-12-24 09-05-07.jpeg");
    expect(nameFor({ name: "table.xlsx", type: "" }, at)).toBe("table.xlsx");
  });

  it("types the paths with a space after them", () => {
    expect(promptText(["/a/b.png", '"/a/c d.css"'])).toBe('/a/b.png "/a/c d.css" ');
    expect(promptText([])).toBe("");
  });

  it("takes video frames evenly, away from the very start and end", () => {
    expect(frameTimes(8, 4)).toEqual([1, 3, 5, 7]);
    expect(frameTimes(Number.NaN)).toEqual([]);
    expect(frameTimes(0)).toEqual([]);
  });

  it("keeps any file and adds a video's frames after it", async () => {
    const saved: string[] = [];
    const save = vi.fn(async (name: string) => (saved.push(name), `/files/${name}`));
    const video = new File(["v"], "anim.mp4", { type: "video/mp4" });
    const css = new File(["c"], "site.css", { type: "text/css" });
    const frames = async () => [new Blob(["1"]), new Blob(["2"])];
    const paths = await keepFiles([css, video], save, frames);
    expect(saved).toEqual(["site.css", "anim.mp4", "anim frame 1.png", "anim frame 2.png"]);
    expect(paths).toHaveLength(4);
  });

  it("keeps a video whose frames can't be taken", async () => {
    const save = async (name: string) => `/f/${name}`;
    const paths = await keepFiles([new File(["v"], "x.mkv", { type: "video/x-matroska" })], save, async () => []);
    expect(paths).toEqual(["/f/x.mkv"]);
  });
});
