// One item of a CLI agent's conversation: the person's words, an answer, an action with its diff or output, a note. Shared
// by the chat of a channel here and of one on another computer.
import { Fragment, type ReactNode } from "react";
import type { FeedItem, FeedTool } from "../api";
import { useT, type Key } from "../i18n";
import { ActionRow, Diff, Markdown } from "./ChatParts";
import type { IconName } from "./Icon";

const TOOL_ICON: Record<FeedTool, IconName> = {
  run: "terminal",
  read: "file",
  edit: "edit",
  write: "filePlus",
  search: "search",
  web: "globe",
  task: "users",
  plan: "list",
  other: "steps",
};

/** A diff this short opens by itself; a longer one waits for a click. */
const DIFF_OPEN_LINES = 40;

function Action({ it }: { it: Extract<FeedItem, { kind: "action" }> }) {
  const t = useT();
  const body = it.diff ?? it.output;
  return (
    <ActionRow
      icon={TOOL_ICON[it.tool]}
      what={t(`flow.chat.tool.${it.tool}` as Key)}
      detail={it.detail}
      running={it.output === null}
      runningLabel={t("flow.chat.running")}
      failed={it.failed}
      failedLabel={t("flow.chat.failed")}
      open={!!it.diff && it.diff.split("\n").length <= DIFF_OPEN_LINES}
    >
      {body ? it.diff ? <Diff text={it.diff} /> : <pre className="local-out small">{it.output}</pre> : null}
    </ActionRow>
  );
}

/** What is on the agent's screen and not in the conversation (`liveLines`). */
export function LiveLines({ lines }: { lines: string[] }) {
  if (!lines.some((l) => l.trim())) return null;
  return (
    <pre className="chat-live small" data-testid="chat-live" dir="auto">
      {lines.join("\n")}
    </pre>
  );
}

/** How a picture of the conversation is drawn; another computer's pictures are fetched first. */
export type Picture = (p: { src: string }) => ReactNode;
const plain: Picture = ({ src }) => <img src={src} alt="" />;

export function FeedItemView({ it, picture = plain }: { it: FeedItem; picture?: Picture }) {
  const t = useT();
  switch (it.kind) {
    case "person":
      return (
        <div className="chat-msg person content-card msg-card">
          {it.images.length > 0 && (
            <div className="chat-images">
              {it.images.map((src, i) => (
                <Fragment key={i}>{picture({ src })}</Fragment>
              ))}
            </div>
          )}
          {it.text && <div className="chat-person-text">{it.text}</div>}
        </div>
      );
    case "agent":
      return (
        <div className="chat-msg agent">
          <Markdown text={it.text} />
        </div>
      );
    case "thinking":
      return (
        <ActionRow icon="info" what={t("flow.chat.thinking")}>
          <div className="small muted local-pre chat-think-text">{it.text}</div>
        </ActionRow>
      );
    case "action":
      return <Action it={it} />;
    case "note":
      return <p className="chat-note muted small">{t(`flow.chat.${it.note}` as Key)}</p>;
  }
}
