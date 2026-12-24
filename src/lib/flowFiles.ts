// Files pasted or dropped into a Flow channel: each is kept by the core (`flow_file_save`) and the agent gets their
// paths typed into its prompt, as if the person had typed them. Any kind of file. A video also gets a few frames as
// pictures, because most agents can look at pictures but not at video.

/** How many frames are taken from a video. */
export const VIDEO_FRAMES = 8;

/** Files carried by a paste or a drop (pictures from the clipboard come as files too). */
export function filesOf(dt: DataTransfer | null | undefined): File[] {
  if (!dt) return [];
  const out: File[] = [];
  if (dt.files?.length) for (const f of Array.from(dt.files)) out.push(f);
  else
    for (const it of Array.from(dt.items ?? [])) {
      if (it.kind !== "file") continue;
      const f = it.getAsFile();
      if (f) out.push(f);
    }
  return out;
}

/** A name for a file that came without one (a screenshot from the clipboard is "image.png" or nothing). */
export function nameFor(f: { name: string; type: string }, now = new Date()): string {
  if (f.name && f.name !== "image.png") return f.name;
  const ext = f.type.split("/")[1]?.replace(/[^a-z0-9]/gi, "") || "bin";
  const p = (n: number) => String(n).padStart(2, "0");
  const stamp = `${now.getFullYear()}-${p(now.getMonth() + 1)}-${p(now.getDate())} ${p(now.getHours())}-${p(now.getMinutes())}-${p(now.getSeconds())}`;
  return `pasted ${stamp}.${ext}`;
}

/** What is typed into the prompt: the paths separated by spaces, with a space after so the person can go on typing. */
export function promptText(paths: string[]): string {
  return paths.length ? `${paths.join(" ")} ` : "";
}

/** Moments to take frames at: evenly over the video, not at the very start and end (often black). */
export function frameTimes(duration: number, n = VIDEO_FRAMES): number[] {
  if (!Number.isFinite(duration) || duration <= 0) return [];
  return Array.from({ length: n }, (_, i) => (duration * (i + 0.5)) / n);
}

/** Frames of a video as PNGs. Empty if the system can't play the format (the agent then gets only the video). */
export async function videoFrames(file: Blob, n = VIDEO_FRAMES, timeoutMs = 15000): Promise<Blob[]> {
  const url = URL.createObjectURL(file);
  const v = document.createElement("video");
  v.muted = true;
  v.preload = "auto";
  v.src = url;
  const once = (ev: string) =>
    new Promise<void>((resolve, reject) => {
      const t = setTimeout(() => reject(new Error("timeout")), timeoutMs);
      v.addEventListener(ev, () => (clearTimeout(t), resolve()), { once: true });
      v.addEventListener("error", () => (clearTimeout(t), reject(new Error("unplayable"))), { once: true });
    });
  try {
    await once("loadeddata");
    const w = v.videoWidth;
    const h = v.videoHeight;
    if (!w || !h) return [];
    // Pictures for an agent: at most 1280 px on the long side is plenty and keeps them small.
    const k = Math.min(1, 1280 / Math.max(w, h));
    const c = document.createElement("canvas");
    c.width = Math.round(w * k);
    c.height = Math.round(h * k);
    const g = c.getContext("2d");
    if (!g) return [];
    const out: Blob[] = [];
    for (const at of frameTimes(v.duration, n)) {
      const seeked = once("seeked");
      v.currentTime = at;
      await seeked;
      g.drawImage(v, 0, 0, c.width, c.height);
      const b = await new Promise<Blob | null>((r) => c.toBlob(r, "image/png"));
      if (b) out.push(b);
    }
    return out;
  } catch {
    return [];
  } finally {
    v.removeAttribute("src");
    v.load();
    URL.revokeObjectURL(url);
  }
}

/** Keep the files and return what to type: each file's path, and for a video its frames' paths after it. */
export async function keepFiles(
  files: File[],
  save: (name: string, bytes: Uint8Array) => Promise<string>,
  frames: (f: Blob) => Promise<Blob[]> = videoFrames,
): Promise<string[]> {
  const paths: string[] = [];
  for (const f of files) {
    const name = nameFor(f);
    paths.push(await save(name, new Uint8Array(await f.arrayBuffer())));
    if (f.type.startsWith("video/")) {
      const stem = name.replace(/\.[^.]+$/, "");
      const shots = await frames(f);
      for (let i = 0; i < shots.length; i++)
        paths.push(await save(`${stem} frame ${i + 1}.png`, new Uint8Array(await shots[i].arrayBuffer())));
    }
  }
  return paths;
}
