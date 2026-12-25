// What opens in place of the chat for a channel of another computer: its changes, costs, a file, a found conversation.
import { useCallback, useEffect, useState, type ReactNode } from "react";
import { remote, type RemoteChannel } from "../../../api/remote";
import { useT } from "../../../i18n";
import { readRemoteConversation } from "../../../lib/remoteFiles";
import { isOpen, type Station } from "../../../lib/remoteStore";
import { useApp } from "../../../state/app";
import { ChannelCosts } from "../../ChannelCosts";
import { ConversationSearch, type FoundHit } from "../../ConversationSearch";
import { ConversationView } from "../../ConversationView";
import { RemoteChanges, RemoteFile } from "./RemoteFiles";

type Panel =
  | { kind: "diff" | "costs" }
  | { kind: "file"; path: string }
  | { kind: "conv"; id: string; turn: number; query: string };

export function useRemotePanels(station: Station | null, channel: RemoteChannel | null) {
  const t = useT();
  const { setPage } = useApp();
  const computer = station?.computer.id ?? "";
  const uid = channel?.uid ?? "";
  // A panel belongs to the channel it was opened on.
  const key = `${computer}/${uid}`;
  const [open, setOpen] = useState<{ key: string; panel: Panel } | null>(null);
  const [searching, setSearching] = useState(false);
  const panel = open?.key === key ? open.panel : null;
  const show = (p: Panel | null) => setOpen(p && { key, panel: p });
  const close = useCallback(() => setOpen(null), []);
  const usage = useCallback(
    async (days: number) => (await remote.call(computer, "usage", { channel: uid, days })).rows,
    [computer, uid],
  );
  const conv = panel?.kind === "conv" ? panel.id : "";
  const readConv = useCallback(() => readRemoteConversation(computer, conv), [computer, conv]);
  const search = useCallback(
    async (query: string): Promise<FoundHit[]> =>
      (await remote.call(computer, "search", { query })).hits.map(({ id, ...h }) => ({ ...h, key: id })),
    [computer],
  );
  useEffect(() => {
    if (!panel) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !e.defaultPrevented && !document.querySelector('[role="dialog"], [role="menu"]'))
        close();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [panel, close]);

  let node: ReactNode = null;
  if (station && panel && isOpen(station)) {
    if (panel.kind === "file") node = <RemoteFile station={station} path={panel.path} onClose={close} />;
    else if (panel.kind === "conv")
      node = <ConversationView key={panel.id} read={readConv} turn={panel.turn} query={panel.query} onClose={close} />;
    else if (channel && panel.kind === "diff")
      node = <RemoteChanges station={station} channel={channel} onClose={close} />;
    else if (channel)
      node = (
        <ChannelCosts
          id={key}
          read={usage}
          agent={channel.agent ?? ""}
          onClose={close}
          onPrices={() => setPage("settings")}
        />
      );
  }
  const name = station?.computer.name ?? "";
  const dialog = searching && station && isOpen(station) && (
    <ConversationSearch
      search={search}
      title={t("remote.searchTitle", { name })}
      hint={t("remote.searchHint", { name })}
      onClose={() => setSearching(false)}
      onOpen={(h, query) => {
        setSearching(false);
        show({ kind: "conv", id: h.key, turn: h.turn, query });
      }}
    />
  );
  return { node, dialog, show, close, search: () => setSearching(true) };
}
