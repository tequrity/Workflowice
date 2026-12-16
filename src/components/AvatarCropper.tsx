// Profile photo crop dialog: round frame, pan by dragging or arrow keys, zoom with the
// slider, mouse wheel, pinch or the + and − keys. react-easy-crop provides gestures and the frame; cropping is avatarCrop.
import { useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import Cropper, { type Area, type Point } from "react-easy-crop";
import { useT } from "../i18n";
import { clampZoom, cropAvatar, ZOOM_MAX, ZOOM_MIN, ZOOM_STEP } from "../lib/avatarCrop";
import { Icon } from "./Icon";
import { Modal } from "./ui";

export function AvatarCropper({
  file,
  onCancel,
  onSave,
}: {
  file: Blob;
  onCancel: () => void;
  onSave: (r: { bytes: Uint8Array; mime: string }) => void | Promise<void>;
}) {
  const t = useT();
  const url = useMemo(() => URL.createObjectURL(file), [file]);
  useEffect(() => () => URL.revokeObjectURL(url), [url]);
  const [crop, setCrop] = useState<Point>({ x: 0, y: 0 });
  const [zoom, setZoomRaw] = useState(1);
  const [busy, setBusy] = useState(false);
  const [broken, setBroken] = useState(false);
  const area = useRef<Area | null>(null);
  const areaBox = useRef<HTMLDivElement>(null);
  const setZoom = (z: number) => setZoomRaw(clampZoom(z));

  // + and − zoom from anywhere in the dialog (arrows pan the photo when the frame has focus; on the slider they zoom).
  const onKey = (e: KeyboardEvent) => {
    if (e.key === "+" || e.key === "=") {
      e.preventDefault();
      setZoom(zoom + ZOOM_STEP);
    } else if (e.key === "-" || e.key === "_" || e.key === "−") {
      e.preventDefault();
      setZoom(zoom - ZOOM_STEP);
    }
  };

  const save = async () => {
    if (!area.current) return;
    setBusy(true);
    try {
      await onSave(await cropAvatar(file, area.current));
    } catch {
      setBroken(true);
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal
      title={t("avatar.cropTitle")}
      onClose={onCancel}
      footer={
        <>
          <button type="button" className="btn" onClick={onCancel}>
            {t("common.cancel")}
          </button>
          <button type="button" className="btn primary" disabled={busy || broken} onClick={save}>
            {t("common.save")}
          </button>
        </>
      }
    >
      <div className="avatar-crop stack" onKeyDown={onKey}>
        {broken ? (
          <p className="error-text" role="alert" style={{ margin: 0 }}>
            {t("avatar.loadFailed")}
          </p>
        ) : (
          <div className="avatar-crop-area" dir="ltr" ref={areaBox}>
            <Cropper
              image={url}
              crop={crop}
              zoom={zoom}
              aspect={1}
              cropShape="round"
              showGrid={false}
              minZoom={ZOOM_MIN}
              maxZoom={ZOOM_MAX}
              zoomSpeed={0.5}
              keyboardStep={10}
              onCropChange={setCrop}
              onZoomChange={setZoom}
              onCropComplete={(_, px) => {
                area.current = px;
              }}
              mediaProps={{ onError: () => setBroken(true) }}
              cropperProps={{ "aria-label": t("avatar.cropArea"), role: "img" }}
              onMediaLoaded={() => focusFrame(areaBox.current)}
            />
          </div>
        )}
        <div className="row avatar-zoom">
          <button
            type="button"
            className="icon-btn sm"
            aria-label={t("avatar.zoomOut")}
            title={t("avatar.zoomOut")}
            disabled={broken || zoom <= ZOOM_MIN}
            onClick={() => setZoom(zoom - ZOOM_STEP * 2)}
          >
            <Icon name="minus" size={16} />
          </button>
          <input
            className="range grow"
            type="range"
            min={ZOOM_MIN}
            max={ZOOM_MAX}
            step={0.01}
            value={zoom}
            disabled={broken}
            aria-label={t("avatar.zoom")}
            onChange={(e) => setZoom(Number(e.target.value))}
          />
          <button
            type="button"
            className="icon-btn sm"
            aria-label={t("avatar.zoomIn")}
            title={t("avatar.zoomIn")}
            disabled={broken || zoom >= ZOOM_MAX}
            onClick={() => setZoom(zoom + ZOOM_STEP * 2)}
          >
            <Icon name="plus" size={16} />
          </button>
        </div>
        <small className="muted">{t("avatar.cropHint")}</small>
      </div>
    </Modal>
  );
}

/** Focus the round frame as soon as the library renders it (after the photo loads), so arrows pan the photo right away. */
function focusFrame(box: HTMLElement | null, tries = 20) {
  const frame = box?.querySelector<HTMLElement>(".reactEasyCrop_CropArea");
  if (frame) frame.focus();
  else if (box?.isConnected && tries > 0) requestAnimationFrame(() => focusFrame(box, tries - 1));
}
