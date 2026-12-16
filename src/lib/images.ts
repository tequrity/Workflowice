// Photos pasted into chat "as photo" are downscaled to a readable size;
// those sent "as file" are passed through unchanged.

export const MAX_PHOTO_SIDE = 1600;

export function fitSize(w: number, h: number, max: number): { w: number; h: number } {
  if (w <= max && h <= max) return { w, h };
  const k = max / Math.max(w, h);
  return { w: Math.round(w * k), h: Math.round(h * k) };
}

export async function shrinkImage(
  file: Blob,
  max = MAX_PHOTO_SIDE,
  quality = 0.85,
): Promise<{ bytes: Uint8Array; mime: string }> {
  const bitmap = await createImageBitmap(file);
  const { w, h } = fitSize(bitmap.width, bitmap.height, max);
  if (w === bitmap.width && h === bitmap.height && file.size < 1.5 * 1024 * 1024) {
    bitmap.close();
    return { bytes: new Uint8Array(await file.arrayBuffer()), mime: file.type || "image/png" };
  }
  const canvas = new OffscreenCanvas(w, h);
  const g = canvas.getContext("2d");
  if (!g) throw new Error("canvas");
  g.drawImage(bitmap, 0, 0, w, h);
  bitmap.close();
  const keepPng = file.type === "image/png" && w * h < 800 * 800;
  const mime = keepPng ? "image/png" : "image/jpeg";
  const blob = await canvas.convertToBlob({ type: mime, quality });
  return { bytes: new Uint8Array(await blob.arrayBuffer()), mime };
}
