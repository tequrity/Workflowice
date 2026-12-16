// Hosting sync from this PC: card state and validation of a manually entered address.
import type { HubFirewall, HubStatus } from "../api";

/** Maximum manual addresses (matches `addrs::MAX_MANUAL` in the core). */
export const MAX_MANUAL = 8;

export type HubState = "error" | "portChanged" | "running" | "starting";

/** What to show on the card's first line. An error outranks a port change: the node is not running at all. */
export function hubState(s: Pick<HubStatus, "running" | "error" | "portChanged">): HubState {
  if (s.error) return "error";
  if (!s.running) return "starting";
  if (s.portChanged) return "portChanged";
  return "running";
}

/** Ranges the node accepts connections from: an address outside them in the QR is useless. */
function privateV4(o: number[]): boolean {
  const [a, b] = o;
  return (
    a === 10 ||
    (a === 172 && b >= 16 && b <= 31) ||
    (a === 192 && b === 168) ||
    (a === 100 && b >= 64 && b <= 127) ||
    (a === 169 && b === 254)
  );
}

export type AddrCheck =
  { ok: true; ip: string } | { ok: false; error: "bad" | "port" | "public" | "loopback" | "dup" | "many" };

/** Manually entered QR address: IPv4 or IPv4:port. The node's own port is not stored separately; a different one is an external
 *  forwarding or tunnel port. The node listens on IPv4 only, so IPv6 is not accepted here.
 *  The core validates again; this is only so the user sees the error before submitting. */
export function checkHubAddress(raw: string, port: number | null, have: string[]): AddrCheck {
  const s = raw.trim();
  const m = /^(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})(?::(\d{1,5}))?$/.exec(s);
  if (!m) return { ok: false, error: "bad" };
  const o = m.slice(1, 5).map(Number);
  if (o.some((x) => x > 255) || o[0] === 0 || o[0] >= 224) return { ok: false, error: "bad" };
  const p = m[5] === undefined ? null : Number(m[5]);
  if (p !== null && (p < 1 || p > 65535)) return { ok: false, error: "port" };
  if (o[0] === 127) return { ok: false, error: "loopback" };
  if (!privateV4(o)) return { ok: false, error: "public" };
  const ip = p === null || p === port ? o.join(".") : `${o.join(".")}:${p}`;
  if (have.includes(ip)) return { ok: false, error: "dup" };
  if (have.length >= MAX_MANUAL) return { ok: false, error: "many" };
  return { ok: true, ip };
}

/** Show the firewall hint only when it is active (or could not be detected) and the port is known. */
export function firewallShown(f: HubFirewall | null): f is HubFirewall & { port: number } {
  return !!f && f.port !== null && !!f.kind && f.kind !== "none";
}
