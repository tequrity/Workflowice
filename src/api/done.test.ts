import { beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn(async () => ({ id: 1 })));
vi.mock("@tauri-apps/api/core", async (original) => ({ ...(await original<object>()), invoke }));

import { api } from ".";
import { onDone } from "./done";

describe("finished work is announced", () => {
  const done = vi.fn();
  beforeEach(() => {
    done.mockClear();
    invoke.mockClear();
    return onDone(done);
  });

  it("when a task is finished or an event is done, once each", async () => {
    await api.taskAction(1, "finish");
    expect(done).toHaveBeenCalledTimes(1);
    await api.setEventStatus(1, "done");
    expect(done).toHaveBeenCalledTimes(2);
  });

  it("not when a task is paused or resumed, or an event is only started or missed", async () => {
    await api.taskAction(1, "pause");
    await api.taskAction(1, "resume");
    await api.setEventStatus(1, "in_progress");
    await api.setEventStatus(1, "missed");
    expect(done).not.toHaveBeenCalled();
  });

  it("not when finishing failed", async () => {
    invoke.mockRejectedValueOnce(new Error("no"));
    await expect(api.taskAction(1, "finish")).rejects.toBeTruthy();
    expect(done).not.toHaveBeenCalled();
  });
});
