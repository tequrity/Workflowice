// Made-up computers and channels for the tests of the remote pages.
import type { RemoteChannel } from "../../api/remote";
import type { Station } from "../../lib/remoteStore";

export const channel = (uid: string, p: Partial<RemoteChannel> = {}): RemoteChannel => ({
  uid,
  name: uid,
  agent: "claude",
  ownCommand: false,
  folder: uid,
  running: true,
  unread: false,
  waiting: false,
  exit: null,
  ...p,
});

export const station = (id: string, p: Partial<Station> = {}): Station => ({
  computer: { id, name: `PC ${id}`, level: "control", added: 0, lastSeen: null },
  contact: "online",
  level: "control",
  channels: [],
  error: null,
  ...p,
});

export const MENU = [
  "Bash command",
  "  npm test",
  "Do you want to proceed?",
  "❯ 1. Yes",
  "  2. Always",
  "  3. No, stop",
];
