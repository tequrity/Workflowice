// Small shared elements: modal dialog, confirmation, toggle, segments, avatar, menu.
import {
  createContext,
  useContext,
  useEffect,
  useRef,
  useState,
  type ChangeEvent,
  type CSSProperties,
  type KeyboardEvent as ReactKeyboardEvent,
  type ReactNode,
} from "react";
import { createPortal } from "react-dom";
import { fileUrl } from "../api";
import { useLang, useT, weekStart } from "../i18n";
import { datePlaceholder, formatDate, parseDate, parseTime, stepTime } from "../lib/dateField";
import { monthGrid, monthTitle, parseDay, today, weekdayShort } from "../lib/dates";
import { Icon } from "./Icon";

// Stack of open dialogs: Esc closes only the topmost. Every dialog listens on window, and stopPropagation doesn't stop
// other listeners on the same node, so without the stack Esc would close the parent dialog too. The topmost is the
// deepest in the React tree (a nested dialog mounts before its parent, so mount order alone won't do); among equals,
// the one opened later.
const ModalDepth = createContext(0);
type ModalEntry = { depth: number; seq: number };
const modalStack: ModalEntry[] = [];
let modalSeq = 0;
const FOCUSABLE = "a[href], button, input, textarea, select, [tabindex]:not([tabindex='-1'])";
function isTopModal(entry: ModalEntry) {
  return modalStack.every(
    (m) => m === entry || m.depth < entry.depth || (m.depth === entry.depth && m.seq < entry.seq),
  );
}

export function Modal({
  title,
  onClose,
  children,
  footer,
  wide,
  sheet,
}: {
  title: ReactNode;
  onClose: () => void;
  children: ReactNode;
  footer?: ReactNode;
  wide?: boolean;
  /** At the bottom of a phone's screen, under the thumb. */
  sheet?: boolean;
}) {
  const t = useT();
  const ref = useRef<HTMLDivElement>(null);
  const depth = useContext(ModalDepth) + 1;
  // The latest close function lives in a ref: the owner creates a new one every render, and an effect depending on it
  // would keep returning the cursor to the first field.
  const close = useRef(onClose);
  useEffect(() => {
    close.current = onClose;
  });
  useEffect(() => {
    const prev = document.activeElement as HTMLElement | null;
    const first = ref.current?.querySelector<HTMLElement>("input, textarea, select, button:not([data-close])");
    first?.focus();
    const entry: ModalEntry = { depth, seq: ++modalSeq };
    modalStack.push(entry);
    const onKey = (e: KeyboardEvent) => {
      // An open date-field calendar handles Esc first, on its own (otherwise Esc would close the whole event dialog).
      if (e.key === "Escape" && !document.querySelector("[data-esc-first]")) {
        e.stopPropagation();
        if (isTopModal(entry)) close.current();
      }
      // Tab doesn't leave the dialog for the page beneath (keyboard, screen reader): from the last field it goes to the
      // first. WebKitGTK sends Shift+Tab as key="Unidentified", code="Tab".
      if ((e.key === "Tab" || e.code === "Tab") && isTopModal(entry) && ref.current) {
        const all = [...ref.current.querySelectorAll<HTMLElement>(FOCUSABLE)].filter(
          (x) => !x.hasAttribute("disabled"),
        );
        if (!all.length) return;
        const [a, z] = [all[0], all[all.length - 1]];
        const inside = ref.current.contains(document.activeElement);
        if (e.shiftKey && (document.activeElement === a || !inside)) {
          e.preventDefault();
          z.focus();
        } else if (!e.shiftKey && (document.activeElement === z || !inside)) {
          e.preventDefault();
          a.focus();
        }
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => {
      window.removeEventListener("keydown", onKey, true);
      modalStack.splice(modalStack.indexOf(entry), 1);
      prev?.focus?.();
    };
  }, [depth]);
  // Into <body>: a card with blur (Frosted Glass) or a transform becomes the containing block for position: fixed, and
  // the dialog would shrink to the width of the card it was opened from.
  return createPortal(
    <div
      className={`backdrop${sheet ? " at-bottom" : ""}`}
      onMouseDown={(e) => e.target === e.currentTarget && onClose()}
    >
      <div
        ref={ref}
        className={`modal raised ${wide ? "wide" : ""}${sheet ? " sheet" : ""}`}
        role="dialog"
        aria-modal="true"
      >
        <div className="modal-head">
          <h2>{title}</h2>
          <button className="icon-btn" data-close onClick={onClose} aria-label={t("common.close")}>
            <Icon name="x" />
          </button>
        </div>
        <ModalDepth.Provider value={depth}>{children}</ModalDepth.Provider>
        {footer && (
          <div className="modal-foot">
            <ModalDepth.Provider value={depth}>{footer}</ModalDepth.Provider>
          </div>
        )}
      </div>
    </div>,
    document.body,
  );
}

export function Confirm({
  text,
  onYes,
  onNo,
  danger,
  yesLabel,
}: {
  text: ReactNode;
  onYes: () => void;
  onNo: () => void;
  danger?: boolean;
  yesLabel?: string;
}) {
  const t = useT();
  return (
    <Modal
      title={t("common.confirm")}
      onClose={onNo}
      footer={
        <>
          <button className="btn" onClick={onNo}>
            {t("common.cancel")}
          </button>
          <button className={`btn ${danger ? "danger" : "primary"}`} onClick={onYes}>
            {yesLabel ?? t("common.yes")}
          </button>
        </>
      }
    >
      <p style={{ margin: 0 }}>{text}</p>
    </Modal>
  );
}

export function Toggle({
  checked,
  onChange,
  label,
  hint,
  children,
}: {
  checked: boolean;
  onChange: (v: boolean) => void;
  label: ReactNode;
  hint?: ReactNode;
  /** A line under the hint (a status), aligned with the label; the switch then stays level with the label. */
  children?: ReactNode;
}) {
  return (
    <label className={children ? "toggle top" : "toggle"}>
      <input type="checkbox" checked={checked} onChange={(e) => onChange(e.target.checked)} />
      <span className="track" />
      <span className="stack" style={{ gap: 2 }}>
        <span>{label}</span>
        {hint && <small className="muted">{hint}</small>}
        {children}
      </span>
    </label>
  );
}

export function Segmented<T extends string>({
  value,
  options,
  onChange,
  label,
}: {
  value: T;
  options: { value: T; label: ReactNode }[];
  onChange: (v: T) => void;
  label?: string;
}) {
  return (
    <div className="seg" role="group" aria-label={label}>
      {options.map((o) => (
        <button key={o.value} type="button" aria-pressed={o.value === value} onClick={() => onChange(o.value)}>
          {o.label}
        </button>
      ))}
    </div>
  );
}

/** Number field with ▲▼ buttons in the theme's style: WebKit's native arrows look foreign in every theme.
 *  The value always stays within `min`…`max`; keyboard arrows and the wheel work as before. */
export function NumberInput({
  value,
  onChange,
  min = 0,
  max = Number.MAX_SAFE_INTEGER,
  step = 1,
  label,
  width,
}: {
  value: number;
  onChange: (n: number) => void;
  min?: number;
  max?: number;
  step?: number;
  label: string;
  width?: number;
}) {
  const t = useT();
  const clamp = (n: number) => Math.min(max, Math.max(min, Number.isFinite(n) ? n : min));
  return (
    <span className="num-field" style={width ? { width } : undefined}>
      <input
        className="input"
        type="number"
        inputMode="numeric"
        min={min}
        max={max}
        step={step}
        value={value}
        aria-label={label}
        onChange={(e) => onChange(clamp(Number(e.target.value)))}
      />
      <span className="num-steps">
        <button
          type="button"
          className="num-step"
          aria-label={t("common.more")}
          disabled={value >= max}
          onClick={() => onChange(clamp(value + step))}
        >
          <Icon name="chevronUp" size={12} />
        </button>
        <button
          type="button"
          className="num-step"
          aria-label={t("common.less")}
          disabled={value <= min}
          onClick={() => onChange(clamp(value - step))}
        >
          <Icon name="chevronDown" size={12} />
        </button>
      </span>
    </span>
  );
}

/**
 * If a field holds an invalid value, focuses it and blocks saving. Otherwise "31.02" or "25:00" would silently keep the
 * old value while the user thinks the new one was saved.
 */
export function hasInvalidField(root: ParentNode | null | undefined): boolean {
  const bad = root?.querySelector<HTMLElement>('[aria-invalid="true"]');
  bad?.focus();
  return !!bad;
}

/** A text field that accepts input on blur (or Enter): `parse` → a value or null (error marker);
 *  `format` shows the accepted value the way the field displays it ("9" → "09:00"). */
function useTypedField(
  shown: string,
  parse: (s: string) => string | null,
  format: (v: string) => string,
  onChange: (v: string) => void,
) {
  const [text, setText] = useState(shown);
  const [bad, setBad] = useState(false);
  const [was, setWas] = useState(shown);
  if (was !== shown) {
    setWas(shown);
    setText(shown);
    setBad(false);
  }
  const accept = (v: string) => {
    setBad(false);
    setText(format(v));
    onChange(v);
  };
  const commit = (): boolean => {
    if (text === shown) {
      setBad(false);
      return true;
    }
    const v = parse(text);
    if (v === null) {
      setBad(true);
      return false;
    }
    accept(v);
    return true;
  };
  return {
    accept,
    props: {
      value: text,
      "aria-invalid": bad || undefined,
      onChange: (e: ChangeEvent<HTMLInputElement>) => setText(e.target.value),
      onBlur: () => {
        commit();
      },
      // Enter works as in a native field: accept and submit the form (after the value updates, hence on the next task).
      onKeyDown: (e: ReactKeyboardEvent<HTMLInputElement>) => {
        if (e.key !== "Enter") return;
        e.preventDefault();
        const form = e.currentTarget.form;
        if (commit() && form) setTimeout(() => form.requestSubmit());
      },
    },
  };
}

/**
 * Date field: "04.12.2026" in the app's language rather than the system's, with its own calendar in the theme's style.
 * The value is "YYYY-MM-DD"; `min`/`max` use the same format.
 */
export function DateInput({
  value,
  onChange,
  min,
  max,
  label,
  small,
  disabled,
  optional,
}: {
  value: string;
  onChange: (v: string) => void;
  min?: string;
  max?: string;
  label: string;
  small?: boolean;
  disabled?: boolean;
  /** An empty field is a value too (""), e.g. "Repeat until" with no end. */
  optional?: boolean;
}) {
  const t = useT();
  const lang = useLang();
  const inRange = (v: string) => (!min || v >= min) && (!max || v <= max);
  const { accept, props } = useTypedField(
    formatDate(value, lang),
    (s) => {
      if (optional && !s.trim()) return "";
      const v = parseDate(s);
      return v && inRange(v) ? v : null;
    },
    (v) => formatDate(v, lang),
    onChange,
  );
  const [pos, setPos] = useState<{ left: number; top?: number; bottom?: number } | null>(null);
  const box = useRef<HTMLSpanElement>(null);
  const pop = useRef<HTMLDivElement>(null);
  const open = pos !== null;
  const base = parseDay(value || today());
  const [ym, setYm] = useState({ y: base.getFullYear(), m: base.getMonth() });
  const shift = (n: number) =>
    setYm(({ y, m }) => {
      const d = new Date(y, m + n, 1);
      return { y: d.getFullYear(), m: d.getMonth() };
    });
  // The calendar goes into <body> with position: fixed next to the field (inside a scrolling dialog it would be
  // clipped); below, or above the field if it doesn't fit there.
  const toggle = () => {
    if (open || !box.current) {
      setPos(null);
      return;
    }
    setYm({ y: base.getFullYear(), m: base.getMonth() });
    const r = box.current.getBoundingClientRect();
    const left = Math.max(8, Math.min(r.left, window.innerWidth - POP_W - 8));
    setPos(
      window.innerHeight - r.bottom < POP_H + 12 && r.top > window.innerHeight - r.bottom
        ? { left, bottom: window.innerHeight - r.top + 6 }
        : { left, top: r.bottom + 6 },
    );
  };
  // Closed by a click outside the field and calendar, by scrolling beneath it, and by Esc (before the dialog — data-esc-first).
  useEffect(() => {
    if (!open) return;
    const inside = (n: EventTarget | null) =>
      !!n && (box.current?.contains(n as Node) || pop.current?.contains(n as Node));
    const onDown = (e: MouseEvent) => {
      if (!inside(e.target)) setPos(null);
    };
    const onScroll = (e: Event) => {
      if (!inside(e.target)) setPos(null);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setPos(null);
    };
    document.addEventListener("mousedown", onDown);
    document.addEventListener("scroll", onScroll, true);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onDown);
      document.removeEventListener("scroll", onScroll, true);
      document.removeEventListener("keydown", onKey);
    };
  }, [open]);
  const now = today();
  return (
    <span className="num-field date-field" ref={box}>
      <input
        className={small ? "input sm" : "input"}
        inputMode="numeric"
        aria-label={label}
        disabled={disabled}
        placeholder={datePlaceholder(lang)}
        {...props}
      />
      <span className="num-steps">
        <button
          type="button"
          className="num-step date-pick"
          aria-label={t("common.pickDate")}
          title={t("common.pickDate")}
          disabled={disabled}
          aria-expanded={open}
          onClick={toggle}
        >
          <Icon name="calendar" size={14} />
        </button>
      </span>
      {pos &&
        createPortal(
          <div
            ref={pop}
            className="popover raised date-pop"
            role="dialog"
            aria-label={label}
            data-esc-first
            style={pos}
          >
            <div className="cal-head">
              <button
                type="button"
                className="icon-btn sm"
                onClick={() => shift(-1)}
                aria-label={t("cal.prevMonth")}
                title={t("cal.prevMonth")}
              >
                <Icon name="chevronLeft" />
              </button>
              <span>{monthTitle(ym.y, ym.m, lang)}</span>
              <button
                type="button"
                className="icon-btn sm"
                onClick={() => shift(1)}
                aria-label={t("cal.nextMonth")}
                title={t("cal.nextMonth")}
              >
                <Icon name="chevronRight" />
              </button>
            </div>
            <div className="cal-grid">
              {weekdayShort(lang, weekStart(lang)).map((w) => (
                <div key={w} className="cal-wd">
                  {w}
                </div>
              ))}
              {monthGrid(ym.y, ym.m, weekStart(lang)).map(({ day: d, inMonth }) => (
                <button
                  type="button"
                  key={d}
                  disabled={!inRange(d)}
                  aria-label={formatDate(d, lang)}
                  aria-pressed={d === value}
                  className={[
                    "cal-day",
                    inMonth ? "" : "out",
                    d === now ? "today" : "",
                    d === value ? "range-edge" : "",
                  ].join(" ")}
                  onClick={() => {
                    accept(d);
                    setPos(null);
                  }}
                >
                  {parseDay(d).getDate()}
                </button>
              ))}
            </div>
          </div>,
          document.body,
        )}
    </span>
  );
}
const POP_W = 272;
const POP_H = 300;

/** Time field: always 24-hour "17:00", without the system's AM/PM; ▲▼ step by a quarter hour. */
export function TimeInput({
  value,
  onChange,
  label,
  small,
  disabled,
}: {
  value: string;
  onChange: (v: string) => void;
  label: string;
  small?: boolean;
  disabled?: boolean;
}) {
  const t = useT();
  const { props } = useTypedField(value, parseTime, (v) => v, onChange);
  return (
    <span className="num-field time-field">
      <input
        className={small ? "input sm" : "input"}
        inputMode="numeric"
        aria-label={label}
        disabled={disabled}
        placeholder="00:00"
        {...props}
      />
      <span className="num-steps">
        <button
          type="button"
          className="num-step"
          aria-label={t("common.more")}
          disabled={disabled}
          onClick={() => onChange(stepTime(value, 1))}
        >
          <Icon name="chevronUp" size={12} />
        </button>
        <button
          type="button"
          className="num-step"
          aria-label={t("common.less")}
          disabled={disabled}
          onClick={() => onChange(stepTime(value, -1))}
        >
          <Icon name="chevronDown" size={12} />
        </button>
      </span>
    </span>
  );
}

export function Field({
  label,
  hint,
  children,
  error,
}: {
  label: ReactNode;
  hint?: ReactNode;
  children: ReactNode;
  error?: string | null;
}) {
  return (
    <label className="field">
      <span>{label}</span>
      {children}
      {hint && <small>{hint}</small>}
      {error && (
        <small className="error-text" role="alert">
          {error}
        </small>
      )}
    </label>
  );
}

/** The first visible character of a word: emoji (including composite ones, 👩‍💻) whole, not half. */
// One for the whole app, not one per avatar in every chat record.
let segmenter: Intl.Segmenter | null | undefined;
function firstChar(word: string | undefined): string {
  if (!word) return "";
  const seg = (segmenter ??=
    typeof Intl !== "undefined" && "Segmenter" in Intl
      ? new Intl.Segmenter(undefined, { granularity: "grapheme" })
      : null);
  return seg ? (seg.segment(word)[Symbol.iterator]().next().value?.segment ?? "") : (Array.from(word)[0] ?? "");
}

export function initials(name: string): string {
  const parts = name.trim().split(/\s+/).filter(Boolean);
  return ((firstChar(parts[0]) || "?") + firstChar(parts[1])).toUpperCase();
}

export function Avatar({
  name,
  color,
  avatarId,
  size,
  className,
}: {
  name: string;
  color: string;
  avatarId?: string | null;
  size?: "lg";
  className?: string;
}) {
  return (
    <span
      className={`avatar ${size ?? ""} ${className ?? ""}`.trim()}
      style={{ "--avatar": color } as CSSProperties}
      aria-hidden="true"
    >
      {avatarId ? <img src={fileUrl(avatarId)} alt="" /> : initials(name)}
    </span>
  );
}

/** A popup menu that closes on a click outside it and on Esc. */
export function usePopover() {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const onDown = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) setOpen(false);
    };
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && setOpen(false);
    document.addEventListener("mousedown", onDown);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onDown);
      document.removeEventListener("keydown", onKey);
    };
  }, [open]);
  return { open, setOpen, ref };
}
