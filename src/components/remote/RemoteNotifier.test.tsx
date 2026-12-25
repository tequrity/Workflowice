// "The agent waits for you" from another computer.
import { act, cleanup, render } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { RemoteHappened } from "../../api/remote";
import { channel, station } from "./fixtures";

let tell: (computer: string, e: RemoteHappened) => void = () => {};
const resetRemote = vi.fn();
vi.mock("../../lib/remoteStore", () => ({
  onRemote: (f: typeof tell) => {
    tell = f;
    return () => {
      tell = () => {};
    };
  },
  resetRemote,
  stationOf: () => station("a", { channels: [channel("shop")] }),
}));
const sendNotification = vi.fn();
vi.mock("@tauri-apps/plugin-notification", () => ({
  isPermissionGranted: async () => true,
  requestPermission: async () => "granted",
  sendNotification,
}));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({ requestUserAttention: async () => {} }),
  UserAttentionType: { Informational: 2 },
}));
const playSound = vi.fn(async () => {});
vi.mock("../../lib/sounds", () => ({ playSound, soundSetting: () => "x" }));
const app = { settings: {} as Record<string, unknown> };
vi.mock("../../state/app", () => ({ useApp: () => app }));
const { RemoteNotifier } = await import("./RemoteNotifier");
const { setWatched } = await import("../../lib/remotePick");

const waiting: RemoteHappened = { kind: "channel", channel: "shop", what: "waiting", code: null, message: "secret" };
const happen = (e: RemoteHappened) => act(async () => tell("a", e));
beforeEach(() => {
  vi.clearAllMocks();
  app.settings = {};
  setWatched(null);
  vi.spyOn(document, "hasFocus").mockReturnValue(true);
});
afterEach(cleanup);

it("names the channel and the computer, without the agent's words", async () => {
  render(<RemoteNotifier />);
  await happen(waiting);
  expect(sendNotification).toHaveBeenCalledTimes(1);
  const said = JSON.stringify(sendNotification.mock.calls[0]);
  expect(said).toContain("shop");
  expect(said).toContain("PC a");
  expect(said).not.toContain("secret");
});

it("is silent about the channel the person is looking at", async () => {
  setWatched({ computer: "a", uid: "shop" });
  render(<RemoteNotifier />);
  await happen(waiting);
  expect(sendNotification).not.toHaveBeenCalled();
  expect(playSound).not.toHaveBeenCalled();
});

it("is silent about other events, and shows nothing when notifications are off", async () => {
  app.settings = { flowNotify: false };
  render(<RemoteNotifier />);
  await happen({ ...waiting, what: "unread" });
  expect(playSound).not.toHaveBeenCalled();
  await happen(waiting);
  expect(playSound).toHaveBeenCalledTimes(1);
  expect(sendNotification).not.toHaveBeenCalled();
});

it("forgets the computers when the profile is locked", () => {
  render(<RemoteNotifier />).unmount();
  expect(resetRemote).toHaveBeenCalledTimes(1);
});
