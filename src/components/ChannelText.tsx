// "Channel text": the whole Flow channel history as plain text in a dialog. Selection in the terminal itself does not
// extend past the visible screen (the agent runs in tmux, so the app terminal holds only the current screen). Here the
// text is ordinary: select with the mouse while scrolling, Ctrl+C / copy on select, or "Copy all".
import { useEffect, useRef, useState } from "react";
import { api } from "../api";
import { useT } from "../i18n";
import { channelText } from "./FlowTerminal";
import { Icon } from "./Icon";
import { Modal } from "./ui";

export function ChannelText({ id, name, onClose }: { id: number; name: string; onClose: () => void }) {
  const t = useT();
  const [text, setText] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const pre = useRef<HTMLPreElement>(null);

  useEffect(() => {
    let alive = true;
    api
      .flowText(id)
      .catch(() => null)
      .then((s) => {
        if (alive) setText(s ?? channelText(id));
      });
    return () => {
      alive = false;
    };
  }, [id]);

  // Newest at the bottom, as in the terminal.
  useEffect(() => {
    if (text !== null && pre.current) pre.current.scrollTop = pre.current.scrollHeight;
  }, [text]);

  const copyAll = () => {
    if (!text) return;
    navigator.clipboard
      ?.writeText(text)
      .then(() => setCopied(true))
      .catch(() => {});
  };

  return (
    <Modal
      wide
      title={`${t("flow.text")} · ${name}`}
      onClose={onClose}
      footer={
        <>
          <button className="btn" data-close onClick={onClose}>
            {t("common.close")}
          </button>
          <button className="btn primary" disabled={!text} onClick={copyAll}>
            <Icon name="copy" size={15} />
            {copied ? t("common.copied") : t("flow.copyAll")}
          </button>
        </>
      }
    >
      <p className="muted small" style={{ margin: 0 }}>
        {t("flow.textHint")}
      </p>
      <pre ref={pre} className="channel-text" data-testid="channel-text" tabIndex={0}>
        {text ?? ""}
      </pre>
    </Modal>
  );
}
