// Rolling-drum timer digits (Grimoire theme): each character is a separate block keyed by "position + character", so when
// a digit changes React mounts a new block and CSS scrolls it in from above (transform and opacity only, once). Other
// styles, "Reduce motion" and screen readers get plain text.

/** Whether to render drums: only in Grimoire with animation on (the style is read from <html> to avoid depending on app context). */
export function rollOn(root: HTMLElement = document.documentElement): boolean {
  return root.dataset.style === "grimoire" && root.dataset.fx === "on";
}

export function Roll({ text }: { text: string }) {
  if (typeof document === "undefined" || !rollOn()) return <>{text}</>;
  return (
    <span className="roll">
      <span className="sr-only">{text}</span>
      <span aria-hidden="true">
        {[...text].map((ch, i) => (
          <span key={`${i}:${ch}`} className={/\d/.test(ch) ? "roll-d" : "roll-s"}>
            {ch}
          </span>
        ))}
      </span>
    </span>
  );
}
