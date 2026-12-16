import { describe, expect, it } from "vitest";
import { inputQueue } from "./inputQueue";

describe("inputQueue", () => {
  it("sends in order: the next only after the previous one, and input typed meanwhile as one chunk", async () => {
    const got: string[] = [];
    let release!: () => void;
    let first = true;
    const send = (_id: number, d: string) => {
      got.push(d);
      if (first) {
        first = false;
        return new Promise<void>((r) => (release = r));
      }
      return Promise.resolve();
    };
    const put = inputQueue(send);
    put(1, "a");
    put(1, "b");
    put(1, "c");
    expect(got).toEqual(["a"]);
    release();
    await new Promise((r) => setTimeout(r, 0));
    expect(got).toEqual(["a", "bc"]);
  });

  it("a send error does not stop the queue, and channels do not wait for each other", async () => {
    const got: string[] = [];
    const put = inputQueue(async (id, d) => {
      got.push(`${id}:${d}`);
      if (d === "x") throw new Error("channel stopped");
    });
    put(1, "x");
    put(2, "y");
    put(1, "z");
    await new Promise((r) => setTimeout(r, 0));
    expect(got).toEqual(["1:x", "2:y", "1:z"]);
  });
});
