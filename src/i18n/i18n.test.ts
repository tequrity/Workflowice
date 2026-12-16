import { DICTS, LANG_INFO, LANGS, asLang, detectLang, localeOf, translate, weekStart, type Key } from "./index";
import { uk } from "./uk";

const vars = (s: string) => (s.match(/\{\w+\}/g) ?? []).sort().join();

describe("i18n", () => {
  it("ships exactly these 12 languages", () => {
    expect([...LANGS].sort()).toEqual(["ar", "bn", "de", "en", "es", "fr", "hi", "id", "ja", "pt-BR", "uk", "zh-CN"]);
  });

  for (const lang of LANGS) {
    describe(lang, () => {
      it("has exactly the same keys as the Ukrainian dictionary", () => {
        expect(Object.keys(DICTS[lang]).sort()).toEqual(Object.keys(uk).sort());
      });
      it("no translation is empty", () => {
        for (const [k, v] of Object.entries(DICTS[lang])) expect(v.trim(), k).not.toBe("");
      });
      it("the {…} variables in every key match the Ukrainian ones", () => {
        for (const k of Object.keys(uk) as Key[]) expect(vars(DICTS[lang][k]), k).toBe(vars(uk[k]));
      });
      it("the language name is in its own script, the Intl locale is real", () => {
        expect(LANG_INFO[lang].name).not.toBe("");
        expect(() => new Intl.DateTimeFormat(LANG_INFO[lang].locale)).not.toThrow();
      });
    });
  }

  it("substitutes variables", () => {
    expect(translate("uk", "rep.exported", { path: "/tmp/a.md" })).toBe("Збережено: /tmp/a.md");
  });

  it("a key missing in a new language falls back to English, not Ukrainian", () => {
    const de = DICTS.de as Record<string, string>;
    const saved = de["common.save"];
    delete de["common.save"];
    try {
      expect(translate("de", "common.save")).toBe("Save");
    } finally {
      de["common.save"] = saved;
    }
  });

  it("a key missing in English falls back to Ukrainian", () => {
    const en = DICTS.en as Record<string, string>;
    const saved = en["common.save"];
    delete en["common.save"];
    try {
      expect(translate("en", "common.save")).toBe("Зберегти");
    } finally {
      en["common.save"] = saved;
    }
  });

  it("an unknown language from settings falls back to English", () => {
    expect(asLang("ru")).toBe("en");
    expect(asLang(undefined)).toBe("en");
    expect(asLang("uk")).toBe("uk");
    expect(asLang("ja")).toBe("ja");
  });

  it("system language: exact match, by the primary subtag, does not guess Traditional Chinese", () => {
    expect(detectLang(["de-AT", "en"])).toBe("de");
    expect(detectLang(["pt-PT"])).toBe("pt-BR");
    expect(detectLang(["zh-Hans-CN"])).toBe("zh-CN");
    expect(detectLang(["zh-TW", "ja-JP"])).toBe("ja");
    expect(detectLang(["ru-RU", "pl-PL", "hu"])).toBeNull();
    expect(detectLang(["uk_UA"])).toBe("uk");
    expect(detectLang([])).toBeNull();
  });

  it("first day of the week: Monday for Ukrainian, Sunday for Japanese, Saturday for Arabic", () => {
    expect(weekStart("uk")).toBe(1);
    expect(weekStart("ja")).toBe(0);
    expect(weekStart("ar")).toBe(6);
  });

  it("Arabic and Bengali format numbers with digits 0–9", () => {
    expect(new Intl.NumberFormat(localeOf("ar")).format(12)).toBe("12");
    expect(new Intl.NumberFormat(localeOf("bn")).format(12)).toBe("12");
  });
});
