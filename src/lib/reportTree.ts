// Expanding sub-items in a report: the core puts <span data-wf="m|s:ID:0|1"> marks next to topics and
// sub-items that have something to expand; here they become arrows.

export type ReportNode = { kind: "message" | "step"; id: number; open: boolean };

/** "m:12:1" → topic 12, expanded; invalid → null. */
export function parseMark(v: string | null | undefined): ReportNode | null {
  const m = /^([ms]):(\d+):([01])$/.exec(v ?? "");
  if (!m) return null;
  return { kind: m[1] === "m" ? "message" : "step", id: Number(m[2]), open: m[3] === "1" };
}

/** Replace the marks in the displayed report with arrow buttons. Calling again on the same content duplicates nothing. */
export function attachToggles(
  root: HTMLElement,
  labels: { expand: string; collapse: string },
  onToggle: (n: ReportNode) => void,
): void {
  root.querySelectorAll<HTMLElement>("span[data-wf]").forEach((span) => {
    const node = parseMark(span.dataset.wf);
    if (!node) return;
    const b = document.createElement("button");
    b.type = "button";
    b.className = "rep-toggle";
    b.setAttribute("aria-expanded", String(node.open));
    const label = node.open ? labels.collapse : labels.expand;
    b.setAttribute("aria-label", label);
    b.title = label;
    b.onclick = (e) => {
      e.preventDefault();
      onToggle(node);
    };
    span.replaceWith(b);
  });
}
