import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { RemoteChannel, RemoteNews } from "../api/remote";

let tell: (n: RemoteNews) => void = () => {};
const computers = vi.fn();
const call = vi.fn();
const probe = vi.fn();
const watch = vi.fn(async () => {});
vi.mock("@tauri-apps/api/core", async (orig) => ({ ...(await orig<object>()), isTauri: () => true }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (_: string, f: (e: { payload: RemoteNews }) => void) => {
    tell = (payload) => f({ payload });
    return () => {
      tell = () => {};
    };
  },
}));
vi.mock("../api/remote", async (orig) => ({
  ...(await orig<object>()),
  remote: { computers, call, probe, watch, wake: async () => {} },
}));
vi.mock("./platform", async (orig) => ({ ...(await orig<object>()), isAndroid: () => true }));
const store = await import("./remoteStore");

const ch = (uid: string, o: Partial<RemoteChannel> = {}) => ({ uid, name: uid, waiting: false, unread: false, ...o });
const pc = (id: string) => ({ id, name: id, level: "control", added: 0, lastSeen: null });
const settle = () => vi.advanceTimersByTimeAsync(0);
const online = () => tell({ type: "state", computer: "a", state: "online" });

beforeEach(async () => {
  vi.useFakeTimers();
  computers.mockResolvedValue([pc("a"), pc("b")]);
  call.mockReset().mockResolvedValue({ channels: [ch("x")] });
  probe.mockReset();
  watch.mockClear();
  store.startRemote();
  await settle();
});
afterEach(() => {
  store.resetRemote();
  vi.useRealTimers();
});

it("watches every computer and reads the channels of one that answers", async () => {
  expect(watch.mock.calls).toEqual([["a"], ["b"]]);
  expect(store.stationOf("a")?.contact).toBe("connecting");
  online();
  await settle();
  expect(store.stationOf("a")).toMatchObject({ contact: "online", channels: [{ uid: "x" }] });
  expect(store.stationOf("b")?.contact).toBe("connecting");
});

it("tells a broken connection from a computer that is off", async () => {
  tell({ type: "state", computer: "b", state: "waiting" });
  expect(store.stationOf("b")?.contact).toBe("offline");
  online();
  await settle();
  tell({ type: "state", computer: "a", state: "waiting" });
  expect(store.stationOf("a")).toMatchObject({ contact: "waiting", channels: [{ uid: "x" }] });
  await vi.advanceTimersByTimeAsync(25_000);
  expect(store.stationOf("a")).toMatchObject({ contact: "offline", channels: null });
});

it("forgets what was shown when the presence has to be confirmed or the access is gone", async () => {
  online();
  await settle();
  tell({ type: "state", computer: "a", state: "confirm" });
  expect(store.stationOf("a")).toMatchObject({ contact: "confirm", channels: null });
  store.confirmed("a");
  await settle();
  expect(store.stationOf("a")?.channels).toHaveLength(1);
  store.noteFault("a", { code: "remote_no_access", message: "no" });
  expect(store.stationOf("a")).toMatchObject({ contact: "closed", channels: null });
});

it("on a phone shows nothing after a long absence until the computer has answered", async () => {
  const look = vi.spyOn(document, "visibilityState", "get");
  const go = (s: DocumentVisibilityState) => {
    look.mockReturnValue(s);
    document.dispatchEvent(new Event("visibilitychange"));
  };
  online();
  await settle();
  go("hidden");
  await vi.advanceTimersByTimeAsync(60_000);
  go("visible");
  expect(store.stationOf("a")).toMatchObject({ contact: "online", channels: [{ uid: "x" }] });
  probe.mockResolvedValue({ level: "control", confirm: true });
  go("hidden");
  await vi.advanceTimersByTimeAsync(15 * 60_000);
  go("visible");
  expect(store.isOpen(store.stationOf("a"))).toBe(false);
  expect(store.stationOf("a")?.channels).toBeNull();
  await settle();
  expect(store.stationOf("a")?.contact).toBe("confirm");
  look.mockRestore();
});

it("reads the list once more, not once per event, when many come together", async () => {
  online();
  await settle();
  call.mockClear();
  for (let i = 0; i < 20; i++) tell({ type: "event", computer: "a", event: { kind: "channels" } });
  await settle();
  expect(call).toHaveBeenCalledTimes(2);
});

it("shows a waiting agent before the list is read again, and passes the event on", async () => {
  online();
  await settle();
  const heard = vi.fn();
  const off = store.onRemote(heard);
  call.mockReturnValue(new Promise(() => {}));
  const event = { kind: "channel", channel: "x", what: "waiting", code: null, message: null } as const;
  tell({ type: "event", computer: "a", event });
  expect(store.stationOf("a")?.channels?.[0].waiting).toBe(true);
  expect(heard).toHaveBeenCalledWith("a", event);
  off();
});

it("follows a change of the level at once", async () => {
  tell({ type: "event", computer: "a", event: { kind: "level", level: "view" } });
  expect(store.stationOf("a")?.level).toBe("view");
});

it("'Try again' says whether the computer is off or refuses", async () => {
  probe.mockRejectedValueOnce({ code: "remote_offline", message: "off" });
  await store.retryComputer("a");
  expect(store.stationOf("a")?.contact).toBe("offline");
  probe.mockRejectedValueOnce({ code: "remote_no_access", message: "no" });
  await store.retryComputer("a");
  expect(store.stationOf("a")?.contact).toBe("closed");
  probe.mockResolvedValueOnce({ ms: 3, level: "view", confirm: true });
  await store.retryComputer("a");
  expect(store.stationOf("a")).toMatchObject({ contact: "confirm", level: "view" });
});

it("an answer for a locked profile isn't shown in the next one", async () => {
  let answer: (v: unknown) => void = () => {};
  call.mockReturnValue(new Promise((r) => (answer = r)));
  online();
  store.resetRemote();
  computers.mockResolvedValue([pc("a")]);
  store.startRemote();
  await settle();
  answer({ channels: [ch("secret")] });
  await settle();
  expect(store.stationOf("a")?.channels).toBeNull();
});
