// Theme background artwork is rasterized once. The Winter Forest trees are hundreds of SVG paths, and glass without
// effects and fog add a `feGaussianBlur` on top. As a CSS image, the engine re-renders the SVG every time the area
// under it repaints: a new page, hover, scrolling in a glass card. Rasterizing happens at an idle moment after the
// style is shown; until then (and where <canvas> cannot produce PNG, e.g. tests) the SVG stays, with the same look.

/** Artwork to rasterize: SVG and its viewBox size; `soft` means blurred (a smaller raster looks the same). */
export type ArtSource = { svg: string; w: number; h: number; soft?: boolean };

/** Maximum raster scale relative to viewBox: 1600 × 2.4 = 3840 px (4K); more only wastes memory. */
export const MAX_SCALE = 2.4;

/** Raster size: sharp artwork fits the largest window on this screen (like `cover`) at device pixel ratio, but no
 *  smaller than its own size; blurred artwork is half that, since the blur erases detail anyway. */
export function rasterSize(
  src: Pick<ArtSource, "w" | "h" | "soft">,
  screen: { w: number; h: number },
  dpr: number,
): [number, number] {
  const cover = Math.max(screen.w / src.w, screen.h / src.h) * Math.max(1, dpr);
  const k = src.soft ? 0.5 : Math.min(MAX_SCALE, Math.max(1, cover));
  return [Math.max(1, Math.round(src.w * k)), Math.max(1, Math.round(src.h * k))];
}

/** PNG encoder on a background thread (artRaster.worker.ts); `null` if there is no Worker or OffscreenCanvas, or it failed. */
let worker: Worker | null | undefined;
let seq = 0;
const waiting = new Map<number, (b: Blob | null) => void>();
function encoder(): Worker | null {
  if (worker !== undefined) return worker;
  try {
    worker =
      typeof Worker !== "undefined" &&
      typeof OffscreenCanvas !== "undefined" &&
      typeof createImageBitmap !== "undefined"
        ? new Worker(new URL("./artRaster.worker.ts", import.meta.url), { type: "module" })
        : null;
  } catch {
    worker = null;
  }
  if (worker) {
    worker.onmessage = (e: MessageEvent<{ id: number; blob: Blob | null }>) => {
      waiting.get(e.data.id)?.(e.data.blob);
      waiting.delete(e.data.id);
    };
    // Failed to load or crashed: encode on the main thread from now on.
    worker.onerror = () => {
      worker?.terminate();
      worker = null;
      for (const f of waiting.values()) f(null);
      waiting.clear();
    };
  }
  return worker;
}

/** PNG from a canvas: on a background thread, falling back to `toBlob` (which encodes synchronously in WebKitGTK). */
async function png(c: HTMLCanvasElement): Promise<Blob | null> {
  const w = encoder();
  if (w) {
    const bitmap = await createImageBitmap(c);
    const id = ++seq;
    const blob = await new Promise<Blob | null>((ok) => {
      waiting.set(id, ok);
      w.postMessage({ id, bitmap }, [bitmap]);
    });
    if (blob) return blob;
  }
  return new Promise<Blob | null>((ok) => c.toBlob(ok, "image/png"));
}

/** SVG → PNG of the given size → `blob:` URL; `null` if the engine cannot (the SVG stays then). */
export async function rasterize(svg: string, w: number, h: number): Promise<string | null> {
  try {
    const img = new Image();
    img.decoding = "async";
    img.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
    await img.decode();
    const c = document.createElement("canvas");
    c.width = w;
    c.height = h;
    const ctx = c.getContext("2d");
    if (!ctx) return null;
    ctx.drawImage(img, 0, 0, w, h);
    const blob = await png(c);
    if (!blob) return null;
    const url = URL.createObjectURL(blob);
    // Decode in advance, otherwise the background could flash empty in the frame where SVG is swapped for the raster.
    const ready = new Image();
    ready.src = url;
    await ready.decode().catch(() => {});
    return url;
  } catch {
    return null;
  }
}

/** The main thread's next idle moment (without requestIdleCallback, shortly). */
export const idle = () =>
  new Promise<void>((ok) => {
    const ric = (globalThis as { requestIdleCallback?: (f: () => void, o?: { timeout: number }) => number })
      .requestIdleCallback;
    if (ric) ric(() => ok(), { timeout: 2000 });
    else setTimeout(ok, 50);
  });

/** Rasterize all artwork one at a time at idle moments. `alive()` means still needed (style or mood unchanged);
 *  if not, or if any one fails, returns `null` and releases the finished URLs. */
export async function rasterizeAll(
  arts: Record<string, ArtSource>,
  screen: { w: number; h: number },
  dpr: number,
  alive: () => boolean,
  make: typeof rasterize = rasterize,
): Promise<Record<string, string> | null> {
  const out: Record<string, string> = {};
  const free = () => {
    for (const u of Object.values(out)) URL.revokeObjectURL(u);
  };
  for (const [name, a] of Object.entries(arts)) {
    await idle();
    if (!alive()) {
      free();
      return null;
    }
    const [w, h] = rasterSize(a, screen, dpr);
    const url = await make(a.svg, w, h);
    if (!url || !alive()) {
      if (url) URL.revokeObjectURL(url);
      free();
      return null;
    }
    out[name] = url;
  }
  return out;
}
