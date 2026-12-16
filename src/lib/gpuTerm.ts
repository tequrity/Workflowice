// GPU rendering for the Flow terminal (WebGL): rows are drawn by a single <canvas> rather than hundreds of DOM nodes,
// so repainting after a theme change or a stream of agent output is cheaper. Without WebGL (acceleration disabled, old
// GPU, remote session) or after context loss, the regular xterm renderer is used and the terminal works as before.
export type GpuAddon = { dispose(): void; onContextLoss(f: () => void): { dispose(): void } };

/** Attach the GPU renderer to the terminal; `false` means the regular one remains. */
export function attachGpuRenderer(
  t: { loadAddon(a: never): void },
  make: () => GpuAddon,
  onFallback: () => void = () => {},
): boolean {
  try {
    const a = make();
    a.onContextLoss(() => {
      a.dispose();
      onFallback();
    });
    t.loadAddon(a as never);
    return true;
  } catch {
    return false;
  }
}
