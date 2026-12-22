import { readdirSync, readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const css = readFileSync(`${process.cwd()}/src/styles.css`, "utf8").replace(/\/\*[\s\S]*?\*\//g, "");
const rules = [...css.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map((m) => ({ sel: m[1].trim(), body: m[2] }));

describe("styles: cost of every style change", () => {
  it("transitions are not on all elements, only on hover-reactive ones", () => {
    const universal = rules.filter((r) => /(^|,)\s*\*\s*(,|$)/.test(r.sel) && /transition\s*:(?!\s*none)/.test(r.body));
    expect(universal.map((r) => r.sel)).toEqual([]);
  });

  it("the transition kill-switch during theme change targets only elements with transitions, not the whole tree", () => {
    const quiet = rules.filter((r) => r.sel.includes("[data-switching]"));
    expect(quiet.length).toBe(1);
    expect(quiet[0].sel).not.toMatch(/\[data-switching\]\s*\*/);
  });
});

describe("styles: no native form controls", () => {
  it("native number spinners are hidden in favour of themed buttons (NumberInput)", () => {
    const hide = rules.filter(
      (r) => r.sel.includes("::-webkit-inner-spin-button") && /appearance\s*:\s*none/.test(r.body),
    );
    expect(hide.length).toBeGreaterThan(0);
  });
  it("the chip close button is flat, without its own background or shadow, so it neither overflows the chip nor covers text", () => {
    const x = rules.find((r) => r.sel === ".chip-x");
    expect(x?.body).toMatch(/box-shadow\s*:\s*none/);
    expect(x?.body).toMatch(/background\s*:\s*transparent/);
  });
});

describe("styles: phone taps without the system highlight", () => {
  const strip = (s: string) => s.replace(/\/\*[\s\S]*?\*\//g, "");
  const themes = readdirSync(`${process.cwd()}/src/theme`)
    .filter((f) => f.endsWith(".css"))
    .map((f) => ({ f, css: strip(readFileSync(`${process.cwd()}/src/theme/${f}`, "utf8")) }));
  const mobile = { f: "mobile.css", css: strip(readFileSync(`${process.cwd()}/src/mobile.css`, "utf8")) };
  it("Android WebView tap highlight is disabled for the whole window", () => {
    const root = rules.find((r) => r.sel === "html" && /-webkit-tap-highlight-color\s*:\s*transparent/.test(r.body));
    expect(root).toBeTruthy();
  });
  it("no style brings the tap highlight back", () => {
    const back = [...themes, mobile]
      .filter((x) => /-webkit-tap-highlight-color\s*:\s*(?!transparent)/.test(x.css))
      .map((x) => x.f);
    expect(back).toEqual([]);
  });
  it("focus ring on buttons and tabs is keyboard-only (:focus-visible), not from touch (:focus)", () => {
    const bad = [{ f: "styles.css", css }, ...themes, mobile].flatMap(({ f, css: c }) =>
      [...c.matchAll(/([^{}]+)\{([^{}]*)\}/g)]
        .filter(
          (m) =>
            /(button|\.nav-item|\.btn|\.icon-btn|\.tab)[^,{]*:focus(?![-\w])/.test(m[1]) &&
            /outline\s*:\s*(?!none)/.test(m[2]),
        )
        .map((m) => `${f}: ${m[1].trim()}`),
    );
    expect(bad).toEqual([]);
  });
});

describe("styles: profile menu above the page panel", () => {
  it("the section rail with an open menu rises above the page panel, dialogs stay higher", () => {
    const r = rules.find((x) => x.sel === ".side:has(.popover)");
    expect(r?.body).toMatch(/position\s*:\s*relative/);
    const z = Number(r?.body.match(/z-index\s*:\s*(\d+)/)?.[1]);
    expect(z).toBeGreaterThanOrEqual(40);
    expect(z).toBeLessThan(50); // dialogs (.backdrop, z-index 50) sit above the menu
  });
});

describe("styles: messages outside the screen are skipped", () => {
  it("a skipped message keeps its estimated height instead of being squeezed to nothing", () => {
    const r = rules.find((x) => x.sel.endsWith(".msg-row") && /content-visibility\s*:\s*auto/.test(x.body));
    expect(r?.body).toMatch(/flex-shrink\s*:\s*0/);
    expect(r?.body).toMatch(/contain-intrinsic-size\s*:\s*auto \d+px/);
    expect(r?.body).toMatch(/overflow-clip-margin/);
  });
});

describe("styles: switches", () => {
  it("an off switch has an outlined track and a fixed neutral knob in both themes, so it shows on any card", () => {
    const track = rules.find((r) => r.sel === ".toggle .track");
    const knob = rules.find((r) => r.sel === ".toggle .track::after");
    expect(track?.body).toMatch(/inset 0 0 0 1\.5px var\(--toggle-off-rim\)/);
    expect(knob?.body).toMatch(/background\s*:\s*var\(--toggle-off\)/);
    for (const sel of [":root", ':root[data-mode="dark"]']) {
      const vars = rules
        .filter((r) => r.sel === sel)
        .map((r) => r.body)
        .join(";");
      expect(vars, sel).toMatch(/--toggle-off\s*:\s*#[0-9a-f]{6}/);
      expect(vars, sel).toMatch(/--toggle-off-rim\s*:/);
    }
  });
  it("an on switch has a clear accent fill, so on and off are told apart by colour as well as by the knob side", () => {
    const on = rules.find((r) => r.sel === ".toggle input:checked + .track");
    expect(on?.body).toMatch(/background\s*:\s*color-mix\(in srgb, var\(--accent\) \d{2}%, var\(--card\)\)/);
  });
});
