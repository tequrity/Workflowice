// Entry marks: emoji or symbols for visual cues only; they never end up in the report or the title.

/** Matches the core (store::messages::MAX_MARK): counted in code points, not UTF-16 halves. */
export const MAX_MARK = 24;

/** Preset marks: the most common ones in one click; any other can be typed in. */
export const MARK_PRESETS = [
  "⭐",
  "🔥",
  "❗",
  "⚠️",
  "✅",
  "⏳",
  "📌",
  "💰",
  "📞",
  "✉️",
  "💡",
  "❓",
  "🔒",
  "🐞",
  "★",
  "●",
  "◆",
  "▲",
  "✓",
  "✗",
  "→",
  "!",
];

/** Clicking a preset mark: append it if absent, remove it if present. */
export function toggleMark(current: string, sym: string): string {
  return current.includes(sym) ? current.split(sym).join("") : current + sym;
}

/** A mark fits: a single line no longer than MAX_MARK characters. */
export function markFits(mark: string): boolean {
  return !/[\r\n]/.test(mark) && [...mark.trim()].length <= MAX_MARK;
}
