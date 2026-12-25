import { beforeEach, expect, it, vi } from "vitest";

const call = vi.fn();
const saveText = vi.fn();
vi.mock("../api/remote", async (orig) => ({ ...(await orig<object>()), remote: { call, saveText } }));
const { gitState, readRemoteConversation, readRemoteDiff, remoteText } = await import("./remoteFiles");

beforeEach(() => {
  call.mockReset();
  saveText.mockReset();
});

it("git: a server that didn't answer isn't shown as up to date", () => {
  const r = { url: "", missingBranch: false, ahead: 0, behind: 0, newerUnknown: false, missingTags: [] };
  const g = gitState("p", {
    local: null,
    remotes: [
      { ...r, name: "a", reachable: true },
      { ...r, name: "b", reachable: false },
    ],
  });
  expect(g.remotes?.map((x) => x.state)).toEqual(["ok", "unreachable"]);
  expect(gitState("p", { local: null, remotes: null }).remotes).toBeNull();
});

it("changes: the files come with the first part, the patch with all", async () => {
  const file = { path: "a", added: 1, removed: 0, untracked: false };
  call
    .mockResolvedValueOnce({
      base: "s",
      commits: 1,
      files: [file],
      truncated: false,
      patch: { text: "+a", next: 2, hash: "h" },
    })
    .mockResolvedValueOnce({
      base: "s",
      commits: 1,
      files: [],
      truncated: false,
      patch: { text: "\n+b", next: null, hash: "h" },
    });
  expect(await readRemoteDiff("pc", "x")).toMatchObject({ files: [file], patch: "+a\n+b", truncated: false });
  call.mockResolvedValueOnce({ base: null, commits: 0, files: [], truncated: false, patch: null });
  expect(await readRemoteDiff("pc", "x")).toBeNull();
});

it("a long conversation is read to the end, and an endless one isn't", async () => {
  const turn = { person: true, at: null, text: "x", actions: [] };
  call.mockResolvedValueOnce({ project: "p", started: null, total: 3, turns: [turn, turn] });
  call.mockResolvedValueOnce({ project: "p", started: null, total: 3, turns: [turn] });
  expect((await readRemoteConversation("pc", "1")).turns).toHaveLength(3);
  expect(call.mock.calls.map((c) => c[2].from)).toEqual([0, 2]);
  call.mockReset().mockResolvedValue({ project: "p", started: null, total: 9e9, turns: [] });
  expect((await readRemoteConversation("pc", "1")).turns).toHaveLength(0);
});

it("each saving goes with the hash the previous one returned", async () => {
  call.mockResolvedValue({ part: { text: "a", next: null, hash: "h0" } });
  const f = remoteText("pc", "a.md", true);
  expect(await f.read()).toBe("a");
  saveText.mockResolvedValueOnce("h1").mockResolvedValueOnce("h2");
  await Promise.all([f.save!("b"), f.save!("c")]);
  expect(saveText.mock.calls).toEqual([
    ["pc", "a.md", "h0", "b"],
    ["pc", "a.md", "h1", "c"],
  ]);
  expect(remoteText("pc", "a.md", false).save).toBeNull();
});
