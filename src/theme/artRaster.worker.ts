// Compresses the background artwork raster to PNG off the main thread: in WebKitGTK `canvas.toBlob` compresses
// synchronously, and a 1600x1000 forest would freeze the window for ~150 ms. Receives a ready raster (ImageBitmap),
// returns PNG.
type Job = { id: number; bitmap: ImageBitmap };
const post = (m: { id: number; blob: Blob | null }) => (self as unknown as Worker).postMessage(m);

self.onmessage = async (e: MessageEvent<Job>) => {
  const { id, bitmap } = e.data;
  try {
    const c = new OffscreenCanvas(bitmap.width, bitmap.height);
    const ctx = c.getContext("2d");
    if (!ctx) throw new Error("no 2d");
    ctx.drawImage(bitmap, 0, 0);
    bitmap.close();
    post({ id, blob: await c.convertToBlob({ type: "image/png" }) });
  } catch {
    post({ id, blob: null });
  }
};
