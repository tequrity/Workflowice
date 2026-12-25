// The centre for a channel of another computer: its chat, its terminal, or the own agent's conversations there.
import { useMemo } from "react";
import type { RemoteChannel } from "../../../api/remote";
import { useT } from "../../../i18n";
import { remoteSource } from "../../../lib/ownAgent";
import { onRemote, type Station } from "../../../lib/remoteStore";
import { OwnAgentChat } from "../../LocalAgentView";
import { RemoteChat } from "./RemoteChat";
import { RemoteTerminal } from "./RemoteTerminal";

export function RemoteStage({
  station,
  channel,
  view,
  phone,
  onTerminal,
  onStart,
}: {
  station: Station;
  channel: RemoteChannel;
  view: "chat" | "term";
  phone: boolean;
  onTerminal: () => void;
  onStart: () => void;
}) {
  const t = useT();
  const computer = station.computer.id;
  const own = useMemo(() => remoteSource(computer, channel.uid, onRemote), [computer, channel.uid]);
  const key = `${computer}/${channel.uid}`;
  const name = station.computer.name;
  if (channel.agent === "local")
    return (
      <OwnAgentChat
        key={key}
        source={own}
        folder={channel.folder ?? ""}
        ready={station.contact === "online" && station.level === "control"}
        notice={
          station.level === "control" ? undefined : (
            <p className="remote-readonly">
              <span>{t("remote.viewOnly", { name })}</span>
            </p>
          )
        }
        enterSends={!phone}
        sendLabel={phone ? undefined : t("remote.send", { name })}
      />
    );
  return view === "term" ? (
    <RemoteTerminal key={key} station={station} channel={channel} phone={phone} />
  ) : (
    <RemoteChat key={key} station={station} channel={channel} phone={phone} onTerminal={onTerminal} onStart={onStart} />
  );
}
