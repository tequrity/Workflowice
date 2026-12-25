// Icon set (line SVGs, colour inherited from text).
const PATHS = {
  chat: "M4 5h16v11H9l-5 4z",
  report: "M7 3h7l5 5v13H7zM14 3v5h5M10 13h6M10 17h6",
  processes: "M5 6h14M5 12h10M5 18h6M19 16v4M17 18h4",
  stats: "M4 20V10M10 20V4M16 20v-7M22 20H2",
  settings:
    "M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM19.4 15a1.6 1.6 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.6 1.6 0 0 0-2.7 1.1V21a2 2 0 1 1-4 0v-.1a1.6 1.6 0 0 0-2.7-1.1l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.6 1.6 0 0 0-1.1-2.7H3a2 2 0 1 1 0-4h.1a1.6 1.6 0 0 0 1.1-2.7l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.6 1.6 0 0 0 2.7-1.1V3a2 2 0 1 1 4 0v.1a1.6 1.6 0 0 0 2.7 1.1l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.6 1.6 0 0 0 1.1 2.7H21a2 2 0 1 1 0 4h-.1a1.6 1.6 0 0 0-1.5 1z",
  help: "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM9.5 9.5a2.5 2.5 0 1 1 3.5 2.3c-.6.3-1 .9-1 1.6v.6M12 17h.01",
  send: "M5 12h14M13 6l6 6-6 6",
  sun: "M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM12 2v2M12 20v2M2 12h2M20 12h2M5 5l1.5 1.5M17.5 17.5L19 19M5 19l1.5-1.5M17.5 6.5L19 5",
  moon: "M20 14A8 8 0 1 1 10 4a6 6 0 0 0 10 10z",
  chevronUp: "M6 15l6-6 6 6",
  chevronDown: "M6 9l6 6 6-6",
  chevronLeft: "M15 6l-6 6 6 6",
  chevronRight: "M9 6l6 6-6 6",
  clip: "M21 11l-8.5 8.5a5 5 0 0 1-7-7L14 4a3.5 3.5 0 0 1 5 5l-8.5 8.5a2 2 0 0 1-3-3L15 7",
  image: "M4 5h16v14H4zM4 15l4-4 5 5M14 14l2-2 4 4M15.5 9.5h.01",
  link: "M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1",
  smile: "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM8.5 14.5s1.2 1.8 3.5 1.8 3.5-1.8 3.5-1.8M9 9.5h.01M15 9.5h.01",
  play: "M7 5l12 7-12 7z",
  stop: "M7 7h10v10H7z",
  phone: "M7 2h10v20H7zM11 18h2",
  pc: "M3 4h18v12H3zM9 20h6M12 16v4",
  terminal: "M4 5h16v14H4zM8 10l3 2-3 2M13 15h4",
  pause: "M8 5v14M16 5v14",
  check: "M5 12l5 5 9-10",
  x: "M6 6l12 12M18 6L6 18",
  edit: "M4 20h4L19 9l-4-4L4 16zM13 7l4 4",
  trash: "M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13",
  clock: "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 7v5l3 2",
  calendar: "M4 6h16v15H4zM4 10h16M8 3v4M16 3v4",
  copy: "M8 8h12v12H8zM4 16V4h12",
  download: "M12 4v11M7 10l5 5 5-5M5 20h14",
  share:
    "M18 8a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM6 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM18 22a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM8.6 13.5l6.8 4M15.4 6.5l-6.8 4",
  history: "M3 12a9 9 0 1 0 3-6.7L3 8M3 3v5h5M12 7v5l3 2",
  plus: "M12 5v14M5 12h14",
  minus: "M5 12h14",
  compress: "M4 8h16M4 16h16M12 2v4M9 4l3 2 3-2M12 22v-4M9 20l3-2 3 2",
  duplicate: "M9 9h11v11H9zM5 15H4V4h11v1M14.5 12v5M12 14.5h5",
  notes: "M6 3h10l4 4v14H6zM6 3H4v18h2M10 9h6M10 13h6M10 17h4",
  star: "M12 3l2.8 5.7 6.2.9-4.5 4.4 1 6.2L12 17.3 6.5 20.2l1-6.2L3 9.6l6.2-.9z",
  ban: "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM5.6 5.6l12.8 12.8",
  more: "M5 12h.01M12 12h.01M19 12h.01",
  search: "M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14zM20 20l-4-4",
  folderPlus: "M3 6h6l2 2h10v11H3zM12 11v6M9 14h6",
  filePlus: "M6 3h9l4 4v14H6zM14 3v5h5M12 11v6M9 14h6",
  restore: "M3 12a9 9 0 1 0 3-6.7L3 8M3 3v5h5",
  fingerprint:
    "M12 11v3a8 8 0 0 1-1.5 4.7M8.5 7.6A5 5 0 0 1 17 11v1.5M7 11a5 5 0 0 1 .3-1.7M14.8 20.2c.7-1.6 1.2-3.4 1.2-5.2V14M4 15.5c.6-1.4 1-2.9 1-4.5a7 7 0 0 1 12.2-4.7M20 13v-2c0-.9-.1-1.7-.4-2.5M9 19.5c.6-1.4 1-3 1-4.5V11a2 2 0 0 1 4 0",
  qr: "M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h2v2h-2zM18 14h2v2h-2zM14 18h2v2h-2zM18 18h2v2h-2zM16 16h2v2h-2z",
  sync: "M21 12a9 9 0 0 0-15.4-6.4L3 8M3 3v5h5M3 12a9 9 0 0 0 15.4 6.4L21 16M16 16h5v5",
  move: "M5 9l-3 3 3 3M9 5l3-3 3 3M15 19l-3 3-3-3M19 9l3 3-3 3M2 12h20M12 2v20",
  lock: "M6 11h12v10H6zM8 11V7a4 4 0 0 1 8 0v4",
  users: "M9 11a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM2 21a7 7 0 0 1 14 0M16 3.5a4 4 0 0 1 0 7.5M22 21a7 7 0 0 0-4-6.3",
  file: "M7 3h7l5 5v13H7zM14 3v5h5",
  up: "M12 19V5M6 11l6-6 6 6",
  down: "M12 5v14M6 13l6 6 6-6",
  palette:
    "M12 21a9 9 0 1 1 9-9c0 2.5-2 3.5-4 3.5h-2a2 2 0 0 0-1.4 3.4A1.3 1.3 0 0 1 12 21zM7.5 11h.01M10 7.5h.01M14.5 7.5h.01M17 11h.01",
  globe:
    "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM3 12h18M12 3c2.5 2.6 3.7 5.6 3.7 9s-1.2 6.4-3.7 9c-2.5-2.6-3.7-5.6-3.7-9S9.5 5.6 12 3z",
  user: "M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM4 21a8 8 0 0 1 16 0",
  folder: "M3 6a1 1 0 0 1 1-1h5l2 2h9a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1z",
  info: "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 11v6M12 7.5h.01",
  tag: "M3 12V4h8l10 10-8 8zM7.5 8.5h.01",
  steps: "M4 6h2M4 12h2M4 18h2M9 6h11M9 12h11M9 18h7",
  bell: "M6 16V11a6 6 0 0 1 12 0v5l2 2H4zM10 20a2 2 0 0 0 4 0",
  bold: "M7 4h6a4 4 0 0 1 0 8H7zM7 12h7a4 4 0 0 1 0 8H7z",
  italic: "M10 4h8M6 20h8M14 4l-4 16",
  underline: "M7 4v7a5 5 0 0 0 10 0V4M5 20h14",
  strike: "M5 12h14M16 6.5A4 4 0 0 0 12 5c-2.2 0-4 1.3-4 3 0 3.5 8 2.5 8 7 0 1.7-1.8 3-4 3a4.5 4.5 0 0 1-4.3-2.5",
  quote: "M7 7h4v6c0 2.5-1.5 4-4 4M14 7h4v6c0 2.5-1.5 4-4 4",
  code: "M8 8l-4 4 4 4M16 8l4 4-4 4",
  list: "M9 6h11M9 12h11M9 18h11M4 6h.01M4 12h.01M4 18h.01",
  olist: "M10 6h10M10 12h10M10 18h10M4 4v4M3 8h2M3 14a1.5 1.5 0 0 1 3 0c0 1-3 2-3 4h3",
  heading: "M6 4v16M18 4v16M6 12h12",
  external: "M14 4h6v6M20 4l-9 9M18 14v6H4V6h6",
} as const;

export type IconName = keyof typeof PATHS;

/**
 * Icons meaning "forward/back", mirrored in right-to-left layouts (Arabic). Done via `scale`, not `transform`, to avoid
 * clashing with icon rotations in CSS.
 */
const FLIP_RTL: ReadonlySet<IconName> = new Set<IconName>([
  "send",
  "chevronLeft",
  "chevronRight",
  "steps",
  "list",
  "olist",
]);

export function Icon({ name, size = 18, className = "" }: { name: IconName; size?: number; className?: string }) {
  return (
    <svg
      className={`icon ${className}`}
      width={size}
      height={size}
      viewBox="0 0 24 24"
      aria-hidden="true"
      data-flip-rtl={FLIP_RTL.has(name) || undefined}
    >
      <path d={PATHS[name]} />
    </svg>
  );
}
