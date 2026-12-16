// "Settings → Flow → Quick commands": snippets inserted into the agent terminal with one button.
import { useState } from "react";
import { useT } from "../i18n";
import { defaultSnippets, snippetsFrom, type Snippet } from "../lib/flow";
import { useApp } from "../state/app";
import { Icon } from "./Icon";
import { Confirm } from "./ui";

export function SnippetsSettings() {
  const t = useT();
  const { settings, setSetting, fail } = useApp();
  const saved = snippetsFrom(settings.flowSnippets, t);
  // Draft: empty rows do not disappear while the user is typing.
  const [draft, setDraft] = useState<Snippet[]>(saved);
  // A just-added command can be named right away: focus goes to its field.
  const [focusNew, setFocusNew] = useState(false);
  const [ask, setAsk] = useState<null | { text: string; yes: string; run: () => void }>(null);
  const save = (list: Snippet[]) => {
    setDraft(list);
    setSetting(
      "flowSnippets",
      list.filter((s) => s.name.trim() && s.text.trim()),
    ).catch(fail);
  };
  const patch = (i: number, p: Partial<Snippet>) => save(draft.map((s, j) => (j === i ? { ...s, ...p } : s)));
  return (
    <div className="stack">
      <p className="muted small" style={{ margin: 0 }}>
        {t("snip.intro")}
      </p>
      {draft.map((s, i) => (
        <div key={i} className="content-card stack" style={{ padding: 10, gap: 6 }}>
          <div className="row">
            <input
              className="input grow"
              value={s.name}
              autoFocus={focusNew && i === draft.length - 1}
              maxLength={60}
              placeholder={t("snip.name")}
              aria-label={t("snip.name")}
              onChange={(e) => patch(i, { name: e.target.value })}
            />
            <label className="row small" style={{ gap: 6, whiteSpace: "nowrap" }}>
              <input type="checkbox" checked={s.enter} onChange={(e) => patch(i, { enter: e.target.checked })} />
              {t("snip.enter")}
            </label>
            <button
              className="icon-btn sm"
              title={t("common.delete")}
              aria-label={`${t("common.delete")}: ${s.name.trim() || t("snip.untitled")}`}
              onClick={() => {
                const run = () => save(draft.filter((_, j) => j !== i));
                if (s.name.trim() || s.text.trim())
                  setAsk({
                    yes: t("common.delete"),
                    text: t("snip.deleteConfirm", { name: s.name.trim() || s.text.trim().slice(0, 40) }),
                    run,
                  });
                else run();
              }}
            >
              <Icon name="trash" size={15} />
            </button>
          </div>
          <textarea
            className="input mono"
            rows={2}
            value={s.text}
            placeholder={t("snip.text")}
            aria-label={t("snip.text")}
            onChange={(e) => patch(i, { text: e.target.value })}
          />
        </div>
      ))}
      <div className="row wrap">
        <button
          className="btn sm"
          disabled={draft.length >= 30}
          onClick={() => {
            setFocusNew(true);
            setDraft([...draft, { name: "", text: "", enter: true }]);
          }}
        >
          <Icon name="plus" size={15} />
          {t("snip.add")}
        </button>
        <button
          className="btn sm"
          onClick={() =>
            setAsk({ yes: t("common.restore"), text: t("snip.resetConfirm"), run: () => save(defaultSnippets(t)) })
          }
        >
          <Icon name="restore" size={15} />
          {t("snip.reset")}
        </button>
      </div>
      {ask && (
        <Confirm
          danger
          text={ask.text}
          yesLabel={ask.yes}
          onNo={() => setAsk(null)}
          onYes={() => {
            const a = ask;
            setAsk(null);
            a.run();
          }}
        />
      )}
    </div>
  );
}
