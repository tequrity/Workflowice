// File bytes to the core. On desktop — as the raw call body (Tauri's custom protocol, no copies). On Android
// Tauri sends calls only via postMessage, which has no raw bytes, and a `Uint8Array` would turn into a JSON array
// of numbers — four times larger and slow. So there we use base64: a small file in one `{ b64 }` call, a large one
// in chunks (`upload_chunk`) followed by the command itself with an `x-upload` header. Parsing in the core is `src-tauri/src/upload.rs`.
import { invoke } from "@tauri-apps/api/core";
import { isAndroid } from "./platform";

/** Chunk size before base64: ~5.3 MB of text per WebView bridge call. */
export const CHUNK = 4 * 1024 * 1024;

/** base64 done by the browser (FileReader runs in native code and doesn't block the page on large files). */
export function toBase64(bytes: Uint8Array): Promise<string> {
  return new Promise((resolve, reject) => {
    const r = new FileReader();
    r.onload = () => {
      const s = String(r.result);
      resolve(s.slice(s.indexOf(",") + 1));
    };
    r.onerror = () => reject(r.error);
    r.readAsDataURL(new Blob([bytes as BlobPart]));
  });
}

const newId = () =>
  typeof crypto !== "undefined" && "randomUUID" in crypto
    ? crypto.randomUUID()
    : `${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`;

/** Call a core command that takes a file, with metadata in headers. */
export async function sendBytes<T>(
  cmd: string,
  bytes: Uint8Array,
  headers: Record<string, string>,
  android = isAndroid(),
): Promise<T> {
  if (!android) return invoke<T>(cmd, bytes, { headers });
  if (bytes.length <= CHUNK) return invoke<T>(cmd, { b64: await toBase64(bytes) }, { headers });
  const id = newId();
  try {
    for (let offset = 0; offset < bytes.length; offset += CHUNK) {
      const data = await toBase64(bytes.subarray(offset, offset + CHUNK));
      await invoke<number>("upload_chunk", { id, offset, data });
    }
    return await invoke<T>(cmd, {}, { headers: { ...headers, "x-upload": id } });
  } catch (e) {
    await invoke("upload_cancel", { id }).catch(() => {});
    throw e;
  }
}
