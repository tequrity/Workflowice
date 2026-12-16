// Profile photo cropping: the user picks a round part of the photo (pan and zoom), and a square no larger than
// AVATAR_SIDE is saved.

/** A rectangle in pixels of the original photo. */
export type CropArea = { x: number; y: number; width: number; height: number };

export const AVATAR_SIDE = 256;
export const ZOOM_MIN = 1;
export const ZOOM_MAX = 4;
export const ZOOM_STEP = 0.1;

export function clampZoom(z: number): number {
  if (!Number.isFinite(z)) return ZOOM_MIN;
  return Math.round(Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, z)) * 100) / 100;
}

/** A whole-pixel square within the photo from the crop area: the library's area is fractional and can be half a pixel wider
 *  than the photo or not quite square — the centre stays the same, the side is the smallest possible. */
export function squareArea(a: CropArea, imgW: number, imgH: number): CropArea {
  const side = Math.max(1, Math.min(Math.round(Math.min(a.width, a.height)), imgW, imgH));
  const clamp = (v: number, max: number) => Math.min(Math.max(0, v), Math.max(0, max));
  const x = clamp(Math.round(a.x + a.width / 2 - side / 2), imgW - side);
  const y = clamp(Math.round(a.y + a.height / 2 - side / 2), imgH - side);
  return { x, y, width: side, height: side };
}

/** Side of the saved photo: no larger than AVATAR_SIDE and never upscales a small photo. */
export function outputSide(area: CropArea): number {
  return Math.max(1, Math.min(AVATAR_SIDE, area.width));
}

/** PNG, WebP and GIF may have transparency — save as PNG (256 × 256 is a few tens of KB); everything else as JPEG. */
export function avatarMime(type: string): "image/png" | "image/jpeg" {
  return /^image\/(png|webp|gif)$/.test(type) ? "image/png" : "image/jpeg";
}

/** Cut the area out of the photo and save an AVATAR_SIDE × AVATAR_SIDE square (or smaller if the photo is small). */
export async function cropAvatar(file: Blob, area: CropArea): Promise<{ bytes: Uint8Array; mime: string }> {
  const bitmap = await createImageBitmap(file);
  try {
    const sq = squareArea(area, bitmap.width, bitmap.height);
    const side = outputSide(sq);
    const canvas = new OffscreenCanvas(side, side);
    const g = canvas.getContext("2d");
    if (!g) throw new Error("canvas");
    g.imageSmoothingQuality = "high";
    g.drawImage(bitmap, sq.x, sq.y, sq.width, sq.height, 0, 0, side, side);
    const mime = avatarMime(file.type);
    const blob = await canvas.convertToBlob({ type: mime, quality: 0.9 });
    return { bytes: new Uint8Array(await blob.arrayBuffer()), mime };
  } finally {
    bitmap.close();
  }
}
