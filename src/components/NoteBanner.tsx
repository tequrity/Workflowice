import { useState } from "react";
import { useT } from "../i18n";

/**
 * Banner above the title. Its position is locked against accidental shifts: it changes only after
 * <kbd>Reposition</kbd>, when the banner can be dragged up or down and the result saved or cancelled.
 */
export function Banner({
  src,
  y,
  onMove,
  onChange,
  onRemove,
}: {
  src: string;
  y: number;
  onMove: (y: number) => void;
  onChange: () => void;
  onRemove: () => void;
}) {
  const t = useT();
  const [edit, setEdit] = useState<number | null>(null);
  const [drag, setDrag] = useState<{ startY: number; from: number } | null>(null);
  const pos = edit ?? y;
  const finish = (save: boolean) => {
    if (save && edit !== null && edit !== y) onMove(edit);
    setEdit(null);
    setDrag(null);
  };
  return (
    <div
      className={`note-banner${edit !== null ? " repositioning" : ""}${drag ? " dragging" : ""}`}
      style={{ backgroundImage: `url("${src}")`, backgroundPosition: `center ${pos * 100}%` }}
      onPointerDown={(e) => {
        if (edit === null || (e.target as HTMLElement).closest("button")) return;
        e.currentTarget.setPointerCapture(e.pointerId);
        setDrag({ startY: e.clientY, from: edit });
      }}
      onPointerMove={(e) => {
        if (drag) setEdit(Math.min(1, Math.max(0, drag.from - (e.clientY - drag.startY) / 200)));
      }}
      onPointerUp={() => setDrag(null)}
      onKeyDown={(e) => {
        if (edit !== null && e.key === "Escape") {
          e.stopPropagation();
          finish(false);
        }
      }}
    >
      {edit !== null && <span className="note-banner-hint">{t("notes.bannerDrag")}</span>}
      <div className="note-banner-actions row">
        {edit === null ? (
          <>
            <button className="btn sm" onClick={onChange}>
              {t("notes.bannerChange")}
            </button>
            <button className="btn sm" onClick={() => setEdit(y)}>
              {t("notes.bannerReposition")}
            </button>
            <button className="btn sm" onClick={onRemove}>
              {t("notes.bannerRemove")}
            </button>
          </>
        ) : (
          <>
            <button className="btn sm primary" onClick={() => finish(true)}>
              {t("notes.bannerSave")}
            </button>
            <button className="btn sm" onClick={() => finish(false)}>
              {t("common.cancel")}
            </button>
          </>
        )}
      </div>
    </div>
  );
}
