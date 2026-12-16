// Emoji and symbol picker: search in Ukrainian or English, groups, recent. Shared by chat, tags and notes.
import { useMemo, useState } from "react";
import { useLang, useT } from "../i18n";
import { GROUP_ICON, pushRecent, searchEmoji, SYMBOLS, useEmoji } from "../lib/emoji";
import { useApp } from "../state/app";

const SHOW = 240;

/** The profile's recent emoji (the `recentEmoji` setting). */
export function useRecentEmoji(): [string[], (e: string) => void] {
  const { settings, setSetting } = useApp();
  const recent = Array.isArray(settings.recentEmoji) ? (settings.recentEmoji as string[]) : [];
  return [recent, (e) => void setSetting("recentEmoji", pushRecent(recent, e))];
}

export function EmojiPicker({
  onPick,
  selected,
  autoFocus,
}: {
  onPick: (e: string) => void;
  selected?: (e: string) => boolean;
  autoFocus?: boolean;
}) {
  const t = useT();
  const lang = useLang();
  const data = useEmoji();
  const [recent, remember] = useRecentEmoji();
  const [q, setQ] = useState("");
  const [tab, setTab] = useState<number | "recent" | "symbols">(recent.length ? "recent" : 0);
  const [more, setMore] = useState(false);

  const shown = useMemo((): { e: string; title: string }[] => {
    if (q.trim()) {
      const sym = searchEmoji(SYMBOLS, q);
      const em = data
        ? searchEmoji(data.list, q).map((x) => ({ e: x.e, title: lang === "uk" ? x.label : x.labelEn }))
        : [];
      return [...em, ...sym.map((s) => ({ e: s.e, title: lang === "uk" ? s.uk : s.en }))];
    }
    if (tab === "recent") return recent.map((e) => ({ e, title: e }));
    if (tab === "symbols") return SYMBOLS.map((s) => ({ e: s.e, title: lang === "uk" ? s.uk : s.en }));
    return (data?.list ?? [])
      .filter((x) => x.g === tab)
      .map((x) => ({ e: x.e, title: lang === "uk" ? x.label : x.labelEn }));
  }, [q, tab, data, recent, lang]);

  const pick = (e: string) => {
    remember(e);
    onPick(e);
  };
  const tabs: { id: number | "recent" | "symbols"; icon: string; label: string }[] = [
    ...(recent.length ? [{ id: "recent" as const, icon: "🕘", label: t("emoji.recent") }] : []),
    ...(data?.groups ?? [])
      .map((g, i) => ({ id: i, icon: GROUP_ICON[i], label: lang === "uk" ? g : EN_GROUPS[i] }))
      .filter((x) => x.icon),
    { id: "symbols" as const, icon: "★", label: t("emoji.symbols") },
  ];
  return (
    <div className="emoji-picker">
      <input
        className="input"
        value={q}
        autoFocus={autoFocus}
        placeholder={t("emoji.search")}
        aria-label={t("emoji.search")}
        onChange={(e) => {
          setQ(e.target.value);
          setMore(false);
        }}
      />
      {!q.trim() && (
        <div className="emoji-tabs" role="tablist">
          {tabs.map((x) => (
            <button
              key={x.id}
              type="button"
              role="tab"
              aria-selected={tab === x.id}
              title={x.label}
              aria-label={x.label}
              onClick={() => {
                setTab(x.id);
                setMore(false);
              }}
            >
              {x.icon}
            </button>
          ))}
        </div>
      )}
      <div className="emoji-grid" role="listbox" aria-label={t("chat.emoji")}>
        {!data && tab !== "symbols" && tab !== "recent" && <p className="muted small">{t("emoji.loading")}</p>}
        {(more ? shown : shown.slice(0, SHOW)).map((x) => (
          <button
            key={x.e}
            type="button"
            role="option"
            aria-selected={selected?.(x.e) ?? false}
            title={x.title}
            aria-label={x.title}
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => pick(x.e)}
          >
            {x.e}
          </button>
        ))}
        {data && q.trim() && shown.length === 0 && <p className="muted small">{t("emoji.nothing")}</p>}
      </div>
      {!more && shown.length > SHOW && (
        <button type="button" className="btn sm" onClick={() => setMore(true)}>
          {t("emoji.more", { n: shown.length - SHOW })}
        </button>
      )}
    </div>
  );
}

const EN_GROUPS = [
  "Smileys & emotion",
  "People & body",
  "Components",
  "Animals & nature",
  "Food & drink",
  "Travel & places",
  "Activities",
  "Objects",
  "Symbols",
  "Flags",
];
