// Entry mark: emoji or symbols as a visual cue only; not included in the report.
import { useState } from "react";
import { api } from "../api";
import { useT } from "../i18n";
import { MARK_PRESETS, markFits, toggleMark } from "../lib/marks";
import { useApp } from "../state/app";
import { EmojiPicker } from "./EmojiPicker";
import { Field, Modal } from "./ui";

export function MarkDialog({
  id,
  mark,
  onClose,
  onSaved,
}: {
  id: number;
  mark: string;
  onClose: () => void;
  onSaved: () => void;
}) {
  const t = useT();
  const { fail } = useApp();
  const [value, setValue] = useState(mark);
  const [more, setMore] = useState(false);
  const save = (v: string) =>
    api
      .markMessage(id, v.trim())
      .then(() => {
        onSaved();
        onClose();
      })
      .catch(fail);
  return (
    <Modal
      title={t("mark.title")}
      onClose={onClose}
      footer={
        <>
          {mark && (
            <button className="btn" onClick={() => void save("")}>
              {t("mark.clear")}
            </button>
          )}
          <span className="grow" />
          <button className="btn" onClick={onClose}>
            {t("common.cancel")}
          </button>
          <button className="btn primary" disabled={!markFits(value)} onClick={() => void save(value)}>
            {t("common.save")}
          </button>
        </>
      }
    >
      <p className="muted small" style={{ marginTop: 0 }}>
        {t("mark.hint")}
      </p>
      <div className="mark-grid" role="group" aria-label={t("mark.presets")}>
        {MARK_PRESETS.map((s) => (
          <button
            key={s}
            type="button"
            className="mark-pick"
            aria-pressed={value.includes(s)}
            onClick={() => setValue((v) => toggleMark(v, s))}
          >
            {s}
          </button>
        ))}
      </div>
      {more ? (
        <div style={{ marginBottom: 12 }}>
          <EmojiPicker onPick={(e) => setValue((v) => toggleMark(v, e))} selected={(e) => value.includes(e)} />
        </div>
      ) : (
        <button type="button" className="btn sm" style={{ marginBottom: 12 }} onClick={() => setMore(true)}>
          {t("mark.more")}
        </button>
      )}
      <Field label={t("mark.own")} error={markFits(value) ? null : t("mark.tooLong")}>
        <input
          className="input"
          value={value}
          onChange={(e) => setValue(e.target.value)}
          autoFocus={!more}
          onKeyDown={(e) => {
            if (e.key === "Enter" && markFits(value)) {
              e.preventDefault();
              void save(value);
            }
          }}
        />
      </Field>
    </Modal>
  );
}
