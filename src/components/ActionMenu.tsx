// Action menu (right click or "⋯"), shared by the notes tree and the Flow projects folder.
import { useEffect, useRef, useState } from "react";
import { Icon, type IconName } from "./Icon";

export type MenuItem = { label: string; icon: IconName; run: () => void; danger?: boolean } | "sep";

/** Closes on outside click, Esc and scroll. */
export function ActionMenu({
  menu,
  onClose,
  items,
}: {
  menu: { x: number; y: number };
  onClose: () => void;
  items: MenuItem[];
}) {
  const ref = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState({ left: menu.x, top: menu.y });
  useEffect(() => {
    const el = ref.current;
    if (el) {
      const r = el.getBoundingClientRect();
      setPos({
        left: Math.min(menu.x, window.innerWidth - r.width - 8),
        top: Math.min(menu.y, window.innerHeight - r.height - 8),
      });
      el.querySelector("button")?.focus();
    }
    const down = (e: MouseEvent) => {
      if (!ref.current?.contains(e.target as Node)) onClose();
    };
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    document.addEventListener("mousedown", down);
    document.addEventListener("keydown", key);
    window.addEventListener("resize", onClose);
    return () => {
      document.removeEventListener("mousedown", down);
      document.removeEventListener("keydown", key);
      window.removeEventListener("resize", onClose);
    };
  }, [menu, onClose]);
  return (
    <div ref={ref} className="popover raised note-menu" role="menu" style={{ position: "fixed", ...pos }}>
      {items.map((i, k) =>
        i === "sep" ? (
          <div key={k} className="menu-sep" />
        ) : (
          <button
            key={k}
            role="menuitem"
            className="menu-item"
            style={i.danger ? { color: "var(--danger)" } : undefined}
            onClick={() => {
              onClose();
              i.run();
            }}
          >
            <span className="row" style={{ gap: 10 }}>
              <Icon name={i.icon} size={16} />
              {i.label}
            </span>
          </button>
        ),
      )}
    </div>
  );
}
