// Access to the local network on Android 17+ (LocalNetwork.kt). Without the permission Android drops packets to private
// addresses, at home and in a VPN alike, and a connection only times out. Everywhere else access counts as granted.
// Before contacting an address use useLocalNetwork() (components/LocalNetwork): it explains, then asks.

type Answer = { granted: boolean; blocked: boolean };

declare global {
  interface Window {
    /** Android only. */
    WfLocalNetwork?: { granted(): boolean; ask(): void; openSettings(): void };
    __wfLocalNetwork?: (answer: Answer) => void;
  }
}

function ipv4(host: string): number[] | null {
  const m = /^(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})$/.exec(host);
  const p = m?.slice(1).map(Number);
  return p?.every((n) => n < 256) ? p : null;
}

/** Whether `host`, `host:port` or `[v6]:port` is in the ranges Android 17 treats as local (this device itself isn't). */
export function isLocalAddress(address: string): boolean {
  const a = address.trim().toLowerCase();
  const v6 = /^\[([^\]]+)\]/.exec(a)?.[1] ?? (a.split(":").length > 2 ? a : null);
  if (v6) {
    const mapped = /^::ffff:([\d.]+)$/.exec(v6);
    if (mapped) return isLocalAddress(mapped[1]);
    // fc00::/7 (private, VPN) and fe80::/10 (this link).
    return /^f[cd][0-9a-f]{2}:/.test(v6) || /^fe[89ab][0-9a-f]:/.test(v6);
  }
  const host = a.split(":")[0];
  const ip = ipv4(host);
  if (!ip) return /\.(local|lan|home\.arpa|internal)$/.test(host);
  const [x, y] = ip;
  return (
    x === 10 ||
    (x === 172 && y >= 16 && y < 32) ||
    (x === 192 && y === 168) ||
    (x === 169 && y === 254) ||
    // Carrier NAT range: also Tailscale.
    (x === 100 && y >= 64 && y < 128)
  );
}

export const localNetworkGranted = () => window.WfLocalNetwork?.granted() ?? true;

/** Whether reaching these addresses needs a permission the user hasn't given. */
export const needsLocalNetwork = (addresses: readonly string[]) =>
  addresses.some(isLocalAddress) && !localNetworkGranted();

/** Android's own question. `blocked`: Android won't show it again, only its settings help. */
export function askLocalNetwork(): Promise<Answer> {
  return new Promise((resolve) => {
    window.__wfLocalNetwork = (answer) => {
      delete window.__wfLocalNetwork;
      resolve(answer);
    };
    window.WfLocalNetwork!.ask();
  });
}

export const openLocalNetworkSettings = () => window.WfLocalNetwork?.openSettings();
