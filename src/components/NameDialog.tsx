// Ask for one name: a channel, a folder, a file.
import { useState } from "react";
import { useT } from "../i18n";
import { Field, Modal } from "./ui";

export function NameDialog({
  title,
  initial,
  onClose,
  onSave,
}: {
  title: string;
  initial: string;
  onClose: () => void;
  onSave: (v: string) => void;
}) {
  const t = useT();
  const [v, setV] = useState(initial);
  return (
    <Modal
      title={title}
      onClose={onClose}
      footer={
        <>
          <button className="btn" onClick={onClose}>
            {t("common.cancel")}
          </button>
          <button className="btn primary" disabled={!v.trim()} onClick={() => onSave(v)}>
            {t("common.save")}
          </button>
        </>
      }
    >
      <form
        onSubmit={(e) => {
          e.preventDefault();
          if (v.trim()) onSave(v);
        }}
      >
        <Field label={t("flow.namePrompt")}>
          <input
            className="input"
            value={v}
            maxLength={200}
            onChange={(e) => setV(e.target.value)}
            onFocus={(e) => e.currentTarget.select()}
          />
        </Field>
      </form>
    </Modal>
  );
}
