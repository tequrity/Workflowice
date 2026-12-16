import { describe, expect, it } from "vitest";
import { latestWriter } from "./latestWrite";

const tick = () => new Promise((r) => setTimeout(r, 0));

describe("latestWriter", () => {
  it("slider: while a write is in flight, intermediate values are skipped and the latest is written last", async () => {
    const written: unknown[] = [];
    const pending: (() => void)[] = [];
    const write = latestWriter(
      (_k, v) =>
        new Promise<void>((r) =>
          pending.push(() => {
            written.push(v);
            r();
          }),
        ),
    );
    const all = [write("appearance", 1), write("appearance", 2), write("appearance", 3)];
    await tick();
    pending.shift()!();
    await tick();
    pending.shift()!();
    await Promise.all(all);
    expect(written).toEqual([1, 3]);
  });

  it("the error goes to callers whose value was not saved; different keys do not wait on each other", async () => {
    const write = latestWriter(async (k, v) => {
      if (v === "погано") throw new Error(`${k}: диск`);
    });
    await expect(write("a", "погано")).rejects.toThrow("a: диск");
    await expect(write("b", "добре")).resolves.toBeUndefined();
  });
});
