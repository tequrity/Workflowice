// The terminal of a channel on another computer. As with `tmux attach`, it takes the size of this screen when it is opened
// or touched. If somebody else takes the size meanwhile, it is shown as it is there and scrolled. Nothing the terminal prints reaches this device's clipboard, and
// the terminal's own answers to the program aren't sent: the computer there answers itself.
import { Channel } from "@tauri-apps/api/core";
import { FitAddon } from "@xterm/addon-fit";
import { Terminal } from "@xterm/xterm";
import "@xterm/xterm/css/xterm.css";
import { useCallback, useEffect, useRef, useState } from "react";
import { remote, REMOTE_TERM, type RemoteChannel } from "../../../api/remote";
import { useT } from "../../../i18n";
import { cursorOptions, isCopy, isPaste, parseAttach, passToApp, TERM_OPTIONS, toBytes } from "../../../lib/flow";
import { inputQueue } from "../../../lib/inputQueue";
import { cellsIn, isTerminalReply, phoneFont, withCtrl } from "../../../lib/remoteFlow";
import { markSeen, noteFault, type Station } from "../../../lib/remoteStore";
import { useApp } from "../../../state/app";
import { termFont, termThemeFromCss } from "../../FlowTerminal";
import { Icon } from "../../Icon";

const send = inputQueue((terminal, data) => remote.input(terminal, data, true));

/** How large one letter is by the terminal's own reckoning (what its fit addon uses too), whatever is drawn now. */
function cellOf(x: Terminal) {
  type Inside = {
    _core?: { _renderService?: { dimensions?: { device?: { cell?: { width: number; height: number } } } } };
  };
  const cell = (x as unknown as Inside)._core?._renderService?.dimensions?.device?.cell;
  if (!cell?.width || !cell.height) return null;
  const dpr = window.devicePixelRatio || 1;
  return { width: cell.width / dpr, height: cell.height / dpr, cols: 1, rows: 1 };
}

type Link = "connecting" | "live" | "waiting" | "confirm" | "closed" | "ended";

/** Keys a phone keyboard doesn't have; Ctrl and the button that opens the keyboard stand between them. */
const KEYS: { label: string; data: string; name?: "up" | "down" | "left" | "right" }[] = [
  { label: "Esc", data: "\x1b" },
  { label: "Tab", data: "\t" },
  { label: "Enter", data: "\r" },
  { label: "↑", data: "\x1b[A", name: "up" },
  { label: "Ctrl+C", data: "\x03" },
  { label: "1", data: "1" },
  { label: "3", data: "3" },
  { label: "←", data: "\x1b[D", name: "left" },
  { label: "↓", data: "\x1b[B", name: "down" },
  { label: "→", data: "\x1b[C", name: "right" },
];
const ARROWS = KEYS.filter((k) => k.name).map((k) => k.data);
/** Smaller than this can't be read; the rest is scrolled. */
const MIN_FONT = 5;
/** Around the terminal, both sides together (`.remote-term-box`). */
const PADDING = 16;
/** The phone's keyboard slides in: one new size at the end, not one for every step. */
const SETTLE = 150;
/** A size asked for longer ago than this was lost or is somebody else's by now. */
const ANSWER = 2000;

export function RemoteTerminal({
  station,
  channel,
  phone,
}: {
  station: Station;
  channel: RemoteChannel;
  phone: boolean;
}) {
  const t = useT();
  const { appearance, dark, fail } = useApp();
  const computer = station.computer.id;
  const control = station.level === "control";
  const box = useRef<HTMLDivElement>(null);
  const term = useRef<{ t: Terminal; id: number | null; ask: (itself?: boolean) => void } | null>(null);
  const [link, setLink] = useState<Link>("connecting");
  const [size, setSize] = useState<{ cols: number; rows: number } | null>(null);
  /** The size this screen asked for. */
  const [own, setOwn] = useState<{ cols: number; rows: number } | null>(null);
  const [width, setWidth] = useState(0);
  const [whole, setWhole] = useState(false);
  const [ctrl, setCtrl] = useState(false);
  const [keyboard, setKeyboard] = useState(false);
  const ctrlRef = useRef(false);
  const controlRef = useRef(control);
  const wholeRef = useRef(whole);
  const chosen = Math.max(11, Math.min(20, appearance.fontSize - 1));
  const font = phone ? phoneFont(width - PADDING, chosen) : chosen;
  const look = useRef({ appearance, chosen });
  useEffect(() => {
    ctrlRef.current = ctrl;
    controlRef.current = control;
    wholeRef.current = whole;
    look.current = { appearance, chosen };
  });

  // Agents switch the arrows to application mode: the key has to be sent as the program expects it.
  const press = useCallback((data: string) => {
    const x = term.current;
    if (!x || x.id === null || !controlRef.current) return;
    x.ask();
    const app = x.t.modes.applicationCursorKeysMode && ARROWS.includes(data);
    send(x.id, app ? data.replace("[", "O") : ctrlRef.current ? withCtrl(data) : data);
    setCtrl(false);
  }, []);

  const hasScreen = channel.running || channel.exit !== null;
  useEffect(() => {
    if (!hasScreen || !box.current) return;
    const here = box.current;
    const room = here.parentElement ?? here;
    // The font first: a size asked for with another one would be wrong, and the agent would draw its screen twice.
    setWidth(room.clientWidth);
    const x = new Terminal({
      ...TERM_OPTIONS,
      ...cursorOptions(look.current.appearance),
      fontFamily: termFont,
      fontSize: phone ? phoneFont(room.clientWidth - PADDING, look.current.chosen) : look.current.chosen,
      theme: termThemeFromCss(),
    });
    const fit = new FitAddon();
    x.loadAddon(fit);
    x.open(box.current);
    const me = { t: x, id: null as number | null, ask: (() => {}) as (itself?: boolean) => void };
    term.current = me;
    // A program there may not write to the clipboard here.
    x.parser.registerOscHandler(52, () => true);
    const area = x.textarea;
    if (area) {
      // The phone's keyboard must not "correct" commands.
      for (const [k, v] of Object.entries({ autocomplete: "off", autocorrect: "off", autocapitalize: "none" }))
        area.setAttribute(k, v);
      area.spellcheck = false;
      area.addEventListener("focus", () => setKeyboard(true));
      area.addEventListener("blur", () => setKeyboard(false));
    }
    x.onData((d) => {
      if (me.id === null || !controlRef.current || isTerminalReply(d)) return;
      me.ask();
      send(me.id, ctrlRef.current ? withCtrl(d) : d);
      if (ctrlRef.current) setCtrl(false);
    });
    x.attachCustomKeyEventHandler((ev) => {
      if (ev.type !== "keydown") return true;
      if (passToApp(ev)) return false;
      if (isCopy(ev)) {
        const sel = x.getSelection();
        if (sel) navigator.clipboard.writeText(sel).catch(() => {});
        return false;
      }
      // The browser's own paste event follows: xterm takes the text from it.
      return !isPaste(ev);
    });

    let alive = true;
    const fits = () => {
      if (!phone) return fit.proposeDimensions();
      const s = here.querySelector<HTMLElement>(".xterm-screen");
      if (!s) return null;
      return cellsIn(
        { width: room.clientWidth - PADDING, height: room.clientHeight - PADDING },
        // What is on the page may still be drawn for the size before: judged by it, two sizes would take turns for ever.
        cellOf(x) ?? { width: s.offsetWidth, height: s.offsetHeight, cols: x.cols, rows: x.rows },
      );
    };
    // What was asked for and hasn't been answered yet, and whether somebody else has taken the size since.
    let asked: { cols: number; rows: number; at: number } | null = null;
    let theirs = false;
    /** Take the size of this screen, unless the terminal has it. A device that may only watch can't. */
    const ask = (itself = false) => {
      if (me.id === null || !controlRef.current || wholeRef.current) return;
      const d = fits();
      if (!d?.cols || !d.rows) return;
      setOwn((o) => (o?.cols === d.cols && o.rows === d.rows ? o : { cols: d.cols, rows: d.rows }));
      theirs = false;
      if (x.cols === d.cols && x.rows === d.rows && !asked) return;
      // The answer may still be on its way; a touch or a key asks again all the same.
      if (itself && asked?.cols === d.cols && asked.rows === d.rows && Date.now() - asked.at < ANSWER) return;
      asked = { cols: d.cols, rows: d.rows, at: Date.now() };
      void remote.resize(me.id, d.cols, d.rows).catch(() => {});
    };
    me.ask = ask;
    const touched = () => ask();
    room.addEventListener("pointerdown", touched);
    const sized = (cols: number, rows: number) => {
      if (!cols || !rows) return;
      if (asked?.cols === cols && asked.rows === rows) asked = null;
      // Older sizes may still be on their way; after that, it is somebody else's.
      else if (!asked || Date.now() - asked.at >= ANSWER) theirs = true;
      if (x.cols !== cols || x.rows !== rows) x.resize(cols, rows);
      setSize((s) => (s?.cols === cols && s.rows === rows ? s : { cols, rows }));
    };
    const sink = new Channel<ArrayBuffer | number[]>();
    sink.onmessage = (m) => {
      const b = toBytes(m);
      const drawn = () => {
        if (alive && me.id !== null) void remote.drawn(me.id, b.length).catch(() => {});
        else early += b.length;
      };
      if (!alive || !b.length) return;
      const rest = b.subarray(1);
      switch (b[0]) {
        case REMOTE_TERM.screen: {
          const h = parseAttach(rest);
          if (h.full) x.reset();
          sized(h.cols, h.rows);
          setLink("live");
          x.write(h.rest, drawn);
          return;
        }
        case REMOTE_TERM.output:
          setLink("live");
          x.write(rest, drawn);
          return;
        case REMOTE_TERM.size:
          sized(rest[0] | (rest[1] << 8), rest[2] | (rest[3] << 8));
          break;
        case REMOTE_TERM.end:
          setLink("ended");
          break;
        case REMOTE_TERM.waiting:
          setLink("waiting");
          break;
        case REMOTE_TERM.confirm:
          setLink("confirm");
          noteFault(computer, { code: "remote_confirm" });
          break;
        case REMOTE_TERM.closed:
          setLink("closed");
          break;
      }
      drawn();
    };
    // Messages may come before the terminal's number does.
    let early = 0;
    const attached = remote.attach(computer, channel.uid, null, sink);
    attached
      .then((n) => {
        if (!alive) return;
        me.id = n;
        if (early) void remote.drawn(n, early).catch(() => {});
        markSeen(computer, channel.uid);
        ask();
        if (!phone) x.focus();
      })
      .catch((e) => {
        if (!alive) return;
        noteFault(computer, e);
        setLink("closed");
        fail(e);
      });
    let soon: ReturnType<typeof setTimeout>;
    const ro = new ResizeObserver(() => {
      setWidth(room.clientWidth);
      clearTimeout(soon);
      // The room may change by itself (the keyboard, a message above): that doesn't take the size back from somebody.
      soon = setTimeout(() => !theirs && ask(true), phone ? SETTLE : 16);
    });
    ro.observe(room);
    return () => {
      alive = false;
      ro.disconnect();
      clearTimeout(soon);
      room.removeEventListener("pointerdown", touched);
      attached.then((n) => remote.detach(n)).catch(() => {});
      term.current = null;
      x.dispose();
      setLink("connecting");
      setSize(null);
      setOwn(null);
    };
  }, [computer, channel.uid, hasScreen, phone, fail]);

  // Theme and font of the app; "whole width" makes the font so small that every column fits.
  useEffect(() => {
    const r = requestAnimationFrame(() => {
      const x = term.current;
      const el = box.current;
      if (!x || !el) return;
      let px = font;
      if (whole && size) {
        const wide = el.querySelector<HTMLElement>(".xterm-screen")?.offsetWidth;
        const now = x.t.options.fontSize ?? font;
        const room = el.parentElement?.clientWidth ?? el.clientWidth;
        if (wide) px = Math.max(MIN_FONT, Math.min(font, Math.floor(((room - PADDING) / wide) * now * 4) / 4));
      }
      if (x.t.options.fontSize !== px) {
        x.t.options.fontSize = px;
        x.ask(true);
      }
      const theme = termThemeFromCss();
      if (JSON.stringify(x.t.options.theme) !== JSON.stringify(theme)) x.t.options.theme = theme;
    });
    return () => cancelAnimationFrame(r);
  }, [appearance, dark, font, whole, size]);

  if (!hasScreen) return <p className="muted chat-empty">{t("remote.noScreen")}</p>;
  const note =
    link === "connecting"
      ? t("common.loading")
      : link === "waiting"
        ? t("remote.reconnecting", { name: station.computer.name })
        : link === "closed" || link === "ended"
          ? t("remote.termEnded")
          : null;
  const off = link !== "live";
  const mine = !!size && own?.cols === size.cols && own.rows === size.rows;
  const shape = size ? `${size.cols}×${size.rows}` : "";
  return (
    <div className={`remote-term${phone ? " phone" : ""}`}>
      <div className="tinfo">
        <span className="grow" role="status">
          {note ?? (!size || mine ? shape : t("remote.termSize", { size: shape }))}
        </span>
        {phone && !mine && (
          <button className="btn ghost sm" aria-pressed={whole} onClick={() => setWhole((v) => !v)}>
            {t(whole ? "remote.termRead" : "remote.termWhole")}
          </button>
        )}
      </div>
      <div className="remote-term-scroll" dir="ltr">
        <div ref={box} className="remote-term-box" data-testid="remote-terminal" />
      </div>
      {!control ? (
        <p className="remote-readonly">
          <Icon name="lock" size={20} />
          <span>{t("remote.viewOnly", { name: station.computer.name })}</span>
        </p>
      ) : (
        phone && (
          <div className="remote-dock">
            <div className="tk" role="group" aria-label={t("remote.keys")}>
              {KEYS.slice(0, 2).map((k) => (
                <Key key={k.label} k={k} off={off} press={press} />
              ))}
              <button className="btn" aria-pressed={ctrl} disabled={off} onClick={() => setCtrl((v) => !v)}>
                Ctrl
              </button>
              {KEYS.slice(2, 4).map((k) => (
                <Key key={k.label} k={k} off={off} press={press} />
              ))}
              <button
                className="btn"
                aria-label={t("remote.keyboard")}
                aria-pressed={keyboard}
                disabled={off}
                // Before the button takes the focus from the terminal, which would hide the keyboard.
                onPointerDown={(e) => e.preventDefault()}
                onClick={() => (keyboard ? term.current?.t.blur() : term.current?.t.focus())}
              >
                Аа
              </button>
              {KEYS.slice(4).map((k) => (
                <Key key={k.label} k={k} off={off} press={press} />
              ))}
            </div>
          </div>
        )
      )}
    </div>
  );
}

function Key({ k, off, press }: { k: (typeof KEYS)[number]; off: boolean; press: (data: string) => void }) {
  const t = useT();
  return (
    <button
      className="btn"
      aria-label={k.name && t(`remote.key.${k.name}`)}
      disabled={off}
      onPointerDown={(e) => e.preventDefault()}
      onClick={() => press(k.data)}
    >
      {k.label}
    </button>
  );
}
