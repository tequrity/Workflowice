// UI language picker: 12 languages don't fit a toggle, so it's a list, each language in its own name and script.
import { LANG_INFO, LANGS, type Lang } from "../i18n";

export function LangSelect({ value, onChange, label }: { value: Lang; onChange: (v: Lang) => void; label: string }) {
  return (
    <select
      className="select lang-select"
      aria-label={label}
      value={value}
      onChange={(e) => onChange(e.target.value as Lang)}
    >
      {LANGS.map((l) => (
        // lang and dir on every option, so each name uses its script's font and Arabic reads right to left.
        <option key={l} value={l} lang={l} dir={LANG_INFO[l].dir}>
          {LANG_INFO[l].name}
        </option>
      ))}
    </select>
  );
}
