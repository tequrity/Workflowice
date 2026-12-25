// Files, git and changes of another computer in the shapes the app's own panels take.
import type { Conversation, GitState, SessionDiff } from "../api";
import { remote, type RemoteOps } from "../api/remote";
import { wholeText } from "./remoteFlow";

type Git = RemoteOps["git"][1]["git"];

export function gitState(dir: string, g: Git): GitState {
  return {
    dir,
    local: g.local,
    remotes:
      g.remotes &&
      g.remotes.map(({ name, url, reachable, ...r }) =>
        reachable ? { name, url, state: "ok", ...r } : { name, url, state: "unreachable", reason: "" },
      ),
  };
}

/** `null`: the folder isn't in git. */
export async function readRemoteDiff(computer: string, channel: string): Promise<SessionDiff | null> {
  let head: Omit<SessionDiff, "patch"> | null = null;
  const patch = await wholeText(async (offset) => {
    const d = await remote.call(computer, "diff", { channel, offset });
    // The list of files comes with the first part.
    if (offset === 0) head = { base: d.base, commits: d.commits, files: d.files, truncated: d.truncated };
    return d.patch;
  });
  if (!patch || !head) return null;
  const h: Omit<SessionDiff, "patch"> = head;
  return { ...h, truncated: h.truncated || patch.cut, patch: patch.text };
}

/** The most turns read, whatever the other computer says it has. */
const MAX_TURNS = 20_000;

export async function readRemoteConversation(computer: string, id: string): Promise<Omit<Conversation, "file">> {
  const turns: Conversation["turns"] = [];
  for (;;) {
    const c = await remote.call(computer, "conversation", { id, from: turns.length });
    turns.push(...c.turns);
    if (!c.turns.length || turns.length >= Math.min(c.total, MAX_TURNS))
      return { project: c.project, started: c.started, turns };
  }
}

/** A text file. Saving sends the hash of what was read, so that a change made there meanwhile isn't lost. */
export function remoteText(computer: string, path: string, writable: boolean) {
  let hash = "";
  let cut = false;
  // One after another: each saving needs the hash the previous one returned.
  let last: Promise<unknown> = Promise.resolve();
  return {
    read: async () => {
      const r = await wholeText(async (offset) => (await remote.call(computer, "readFile", { path, offset })).part);
      hash = r?.hash ?? "";
      cut = !!r?.cut;
      return r?.text ?? "";
    },
    save: writable
      ? (text: string) => {
          const next = last.then(async () => {
            if (cut) throw new Error("only a part of the file was read");
            hash = await remote.saveText(computer, path, hash, text);
          });
          last = next.catch(() => {});
          return next;
        }
      : null,
  };
}
