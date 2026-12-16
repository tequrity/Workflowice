// Note or folder icon: from the sets (curated, Lucide, Tabler) or an emoji; without an icon — a folder or a sheet.
import { createElement, useMemo, useState } from "react";
import type { NodeKind } from "../api";
import { useLang, useT } from "../i18n";
import { FEATURED_ICONS, isIconId, searchIcons, useIcon, useIconList, type IconEntry, type Pack } from "../lib/icons";
import { EmojiPicker } from "./EmojiPicker";
import { Icon } from "./Icon";
import { Modal } from "./ui";

export function NoteIcon({ icon, kind, size = 18 }: { icon: string; kind: NodeKind; size?: number }) {
  const named = !!icon && isIconId(icon);
  const def = useIcon(named ? icon : "");
  if (def) return <IconSvg entry={def} size={size} />;
  if (icon && !named)
    return (
      <span className="note-emoji" style={{ fontSize: size * 0.95, width: size }} aria-hidden="true">
        {icon}
      </span>
    );
  return <Icon name={kind === "folder" ? "folder" : "file"} size={size} className="note-icon muted" />;
}

function IconSvg({ entry, size }: { entry: IconEntry; size: number }) {
  return (
    <svg className="icon note-icon" width={size} height={size} viewBox="0 0 24 24" aria-hidden="true">
      {entry.nodes.map(([tag, attrs], i) => createElement(tag, { key: i, ...attrs }))}
    </svg>
  );
}

const SHOW = 240;
type Filter = "all" | Pack;

/** Icon picker: search in Ukrainian or English across all sets, or an emoji. */
export function IconPicker({
  value,
  onPick,
  onClose,
}: {
  value: string;
  onPick: (icon: string) => void;
  onClose: () => void;
}) {
  const t = useT();
  const [mode, setMode] = useState<"icons" | "emoji">(value && !isIconId(value) ? "emoji" : "icons");
  return (
    <Modal
      title={t("notes.iconTitle")}
      onClose={onClose}
      wide
      footer={
        <button className="btn" onClick={() => onPick("")}>
          {t("notes.iconNone")}
        </button>
      }
    >
      <div className="seg" style={{ marginBottom: 10 }}>
        <button aria-pressed={mode === "icons"} onClick={() => setMode("icons")}>
          {t("notes.icons")}
        </button>
        <button aria-pressed={mode === "emoji"} onClick={() => setMode("emoji")}>
          {t("notes.emoji")}
        </button>
      </div>
      {mode === "icons" ? (
        <IconGrid value={value} onPick={onPick} />
      ) : (
        <EmojiPicker autoFocus onPick={onPick} selected={(e) => e === value} />
      )}
    </Modal>
  );
}

function IconGrid({ value, onPick }: { value: string; onPick: (icon: string) => void }) {
  const t = useT();
  const lang = useLang();
  const [q, setQ] = useState("");
  const [filter, setFilter] = useState<Filter>("all");
  const [more, setMore] = useState(false);
  const lucide = useIconList(filter === "all" || filter === "lucide" || q ? "lucide" : "featured");
  const tabler = useIconList(filter === "all" || filter === "tabler" || q ? "tabler" : "featured");
  const loaded = tabler.length > FEATURED_ICONS.length;

  const list = useMemo(() => {
    if (filter === "featured") return FEATURED_ICONS;
    if (filter === "lucide") return lucide;
    if (filter === "tabler") return tabler;
    // "All": the curated set first, then the rest of Lucide and Tabler.
    const own = new Set(FEATURED_ICONS.map((i) => i.id));
    return [...FEATURED_ICONS, ...(loaded ? lucide.filter((i) => !own.has(i.id)) : []), ...(loaded ? tabler : [])];
  }, [filter, lucide, tabler, loaded]);
  const found = useMemo(
    () => (q.trim() || filter !== "all" ? searchIcons(list, q) : FEATURED_ICONS),
    [list, q, filter],
  );
  const shown = more ? found : found.slice(0, SHOW);
  const name = (i: IconEntry) =>
    i.uk
      ? lang === "uk"
        ? i.uk
        : i.en!
      : `${i.name.replace(/-/g, " ")} · ${i.pack === "tabler" ? "Tabler" : "Lucide"}`;
  const filters: [Filter, string][] = [
    ["all", t("notes.iconsAll")],
    ["featured", t("notes.iconsFeatured")],
    ["lucide", "Lucide"],
    ["tabler", "Tabler"],
  ];

  return (
    <>
      <input
        className="input"
        autoFocus
        placeholder={t("notes.iconSearch")}
        value={q}
        aria-label={t("notes.iconSearch")}
        onChange={(e) => {
          setQ(e.target.value);
          setMore(false);
        }}
      />
      <div className="row" style={{ gap: 8, margin: "8px 0", flexWrap: "wrap" }}>
        <div className="seg">
          {filters.map(([f, label]) => (
            <button
              key={f}
              aria-pressed={filter === f}
              onClick={() => {
                setFilter(f);
                setMore(false);
              }}
            >
              {label}
            </button>
          ))}
        </div>
        <span className="grow" />
        <span className="muted small">
          {q.trim() || filter !== "all" ? t("notes.iconsFound", { n: found.length }) : t("notes.iconsHint")}
        </span>
      </div>
      <div className="icon-grid" role="listbox" aria-label={t("notes.iconTitle")}>
        {shown.map((i) => (
          <button
            key={i.id}
            className="icon-pick"
            role="option"
            aria-selected={value === i.id}
            title={name(i)}
            aria-label={name(i)}
            onClick={() => onPick(i.id)}
          >
            <IconSvg entry={i} size={22} />
          </button>
        ))}
        {!loaded && filter !== "featured" && (q.trim() || filter !== "all") && (
          <p className="muted small">{t("emoji.loading")}</p>
        )}
        {loaded && found.length === 0 && <p className="muted">{t("notes.iconNothing")}</p>}
      </div>
      {!more && found.length > SHOW && (
        <button className="btn sm" style={{ marginTop: 8 }} onClick={() => setMore(true)}>
          {t("emoji.more", { n: found.length - SHOW })}
        </button>
      )}
    </>
  );
}
