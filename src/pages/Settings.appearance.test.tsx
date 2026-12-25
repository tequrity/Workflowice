// Settings → Appearance and Notifications: style controls are shown only where the style uses them;
// switching styles remembers the previous style's settings; "Theme sound" is the default sound choice.
import { fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { OPEN_SECTION, restore } from "../lib/snapshot";
import { DEFAULT_APPEARANCE, type Appearance } from "../theme/tokens";

const setSetting = vi.fn<(key: string, value: unknown) => Promise<void>>(() => Promise.resolve());
let appearance: Appearance = DEFAULT_APPEARANCE;
let settings: Record<string, unknown> = {};
vi.mock("../state/app", () => ({
  useApp: () => ({
    appearance,
    settings,
    setSetting,
    lang: "uk",
    me: null,
    updateMe: vi.fn(),
    info: null,
    appSettings: {},
    updateAppSettings: vi.fn(),
    toast: vi.fn(),
    fail: vi.fn(),
    reloadProfiles: vi.fn(),
    lock: vi.fn(),
  }),
}));
vi.mock("../api", async (orig) => ({
  ...(await orig<typeof import("../api")>()),
  api: { listFonts: async () => [], storageDir: async () => "" },
}));
vi.mock("@tauri-apps/plugin-autostart", () => ({ enable: vi.fn(), disable: vi.fn(), isEnabled: async () => false }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("../layout/Shell", () => ({ TopBar: () => null, useReportTabName: () => "Звіт" }));
const play = vi.fn();
vi.mock("../lib/sounds", async (orig) => ({
  ...(await orig<typeof import("../lib/sounds")>()),
  playSound: (...a: unknown[]) => play(...a),
}));
const { default: Settings } = await import("./Settings");

const openTab = (name: RegExp) => fireEvent.click(screen.getByRole("button", { name }));

beforeEach(() => {
  setSetting.mockClear();
  play.mockClear();
  settings = {};
  sessionStorage.clear();
});

describe("Appearance: style controls", () => {
  it("Cathedral has texture, particles and fog", () => {
    appearance = { ...DEFAULT_APPEARANCE, style: "cathedral" };
    render(<Settings />);
    openTab(/Вигляд/);
    expect(screen.getByText("Фактура")).toBeTruthy();
    expect(screen.getByText("Частинки (жаринки)")).toBeTruthy();
    expect(screen.getByText("Туман")).toBeTruthy();
  });

  it.each(["a", "cyber", "glass"] as const)("style %s has none of these controls", (style) => {
    appearance = { ...DEFAULT_APPEARANCE, style };
    render(<Settings />);
    openTab(/Вигляд/);
    expect(screen.queryByText("Фактура")).toBeNull();
    expect(screen.queryByText("Туман")).toBeNull();
  });

  it("choosing Cathedral applies its accents and remembers the previous style's settings", () => {
    appearance = { ...DEFAULT_APPEARANCE, style: "glass", accent: "#ff9bb3", glow: 0.2 };
    render(<Settings />);
    openTab(/Вигляд/);
    fireEvent.click(screen.getByRole("button", { name: "Собор" }));
    const [key, value] = setSetting.mock.calls.at(-1)!;
    expect(key).toBe("appearance");
    expect(value).toMatchObject({
      style: "cathedral",
      accent: "#e0182a",
      glow: 0.7,
      perStyle: { glass: { accent: "#ff9bb3", glow: 0.2 } },
    });
  });
});

describe("Appearance: Heraldic", () => {
  it("has only texture, no particles or fog; preset accents are gold, champagne, silver, rose gold", () => {
    appearance = { ...DEFAULT_APPEARANCE, style: "heraldic" };
    render(<Settings />);
    openTab(/Вигляд/);
    expect(screen.getByText("Фактура")).toBeTruthy();
    expect(screen.queryByText("Частинки (жаринки)")).toBeNull();
    expect(screen.queryByText("Туман")).toBeNull();
    // Accent colour and second accent: one button per preset colour.
    for (const c of ["#c9a75f", "#d8c49a", "#b9c0cc", "#c99a84"])
      expect(screen.getAllByRole("button", { name: c })).toHaveLength(2);
  });

  it("choosing Heraldic applies gold and a calm glow, and remembers the previous style's settings", () => {
    appearance = { ...DEFAULT_APPEARANCE, style: "cathedral", accent: "#8a3ad0", glow: 0.9 };
    render(<Settings />);
    openTab(/Вигляд/);
    fireEvent.click(screen.getByRole("button", { name: "Геральдика" }));
    const [key, value] = setSetting.mock.calls.at(-1)!;
    expect(key).toBe("appearance");
    expect(value).toMatchObject({
      style: "heraldic",
      accent: "#c9a75f",
      glow: 0.35,
      texture: 0.6,
      perStyle: { cathedral: { accent: "#8a3ad0", glow: 0.9 } },
    });
  });
});

describe("Notifications: Heraldic sounds", () => {
  it("crystal bell, celesta and pocket watch are among the sounds", () => {
    render(<Settings />);
    openTab(/Сповіщення/);
    const names = Array.from((screen.getAllByRole("combobox")[0] as HTMLSelectElement).options).map(
      (o) => o.textContent,
    );
    expect(names).toEqual(expect.arrayContaining(["Кришталевий дзвін", "Челеста", "Кишеньковий годинник"]));
  });
});

describe("Notifications: theme sound", () => {
  it("with no choice all three sounds are 'Theme sound'; preview plays with the sound's purpose", () => {
    appearance = { ...DEFAULT_APPEARANCE, style: "cathedral" };
    render(<Settings />);
    openTab(/Сповіщення/);
    const selects = screen.getAllByRole("combobox") as HTMLSelectElement[];
    expect(selects.slice(0, 3).map((s) => s.value)).toEqual(["theme", "theme", "theme"]);
    fireEvent.click(screen.getAllByRole("button", { name: "Прослухати" })[1]);
    expect(play).toHaveBeenCalledWith("theme", 0.7, "agent");
  });

  it("an explicit user choice is kept", () => {
    settings = { notifySound: "double", reminderSound: "chime" };
    render(<Settings />);
    openTab(/Сповіщення/);
    const selects = screen.getAllByRole("combobox") as HTMLSelectElement[];
    expect(selects.slice(0, 3).map((s) => s.value)).toEqual(["double", "theme", "chime"]);
  });
});

describe("Appearance: Grimoire", () => {
  it("has texture, dust in candlelight and 'Candle follows cursor'; preset accents are amethyst, silver, ruby, patina", () => {
    appearance = { ...DEFAULT_APPEARANCE, style: "grimoire" };
    render(<Settings />);
    openTab(/Вигляд/);
    expect(screen.getByText("Фактура")).toBeTruthy();
    expect(screen.getByText("Порошинки у світлі свічки")).toBeTruthy();
    expect(screen.getByText("Свічка йде за курсором")).toBeTruthy();
    expect(screen.queryByText("Туман")).toBeNull();
    for (const c of ["#a678ff", "#c8cfe0", "#d23b55", "#4fb3a0"])
      expect(screen.getAllByRole("button", { name: c })).toHaveLength(2);
  });

  it("the candle can be turned off on its own without changing the rest", () => {
    appearance = { ...DEFAULT_APPEARANCE, style: "grimoire", candle: true, particles: true };
    render(<Settings />);
    openTab(/Вигляд/);
    fireEvent.click(screen.getByText("Свічка йде за курсором"));
    const [key, value] = setSetting.mock.calls.at(-1)!;
    expect(key).toBe("appearance");
    expect(value).toMatchObject({ style: "grimoire", candle: false, particles: true });
  });

  it("other styles have no candle control", () => {
    appearance = { ...DEFAULT_APPEARANCE, style: "cathedral" };
    render(<Settings />);
    openTab(/Вигляд/);
    expect(screen.queryByText("Свічка йде за курсором")).toBeNull();
  });
});

describe("Notifications: Grimoire sounds", () => {
  it("singing bowl, quill and bell, page and choir, seal strike and cracked gong are among the sounds", () => {
    render(<Settings />);
    openTab(/Сповіщення/);
    const names = Array.from((screen.getAllByRole("combobox")[0] as HTMLSelectElement).options).map(
      (o) => o.textContent,
    );
    expect(names).toEqual(
      expect.arrayContaining(["Співоча чаша", "Перо й дзвоник", "Сторінка й хор", "Удар печатки", "Тріснутий гонг"]),
    );
  });
});

describe("Appearance: Ice Citadel", () => {
  it("has texture, snow, 'Northern lights' and 'Frost'; preset accents are glacier turquoise, aurora green and violet, platinum", () => {
    appearance = { ...DEFAULT_APPEARANCE, style: "citadel" };
    render(<Settings />);
    openTab(/Вигляд/);
    expect(screen.getByText("Фактура")).toBeTruthy();
    expect(screen.getByText("Сніг і крижаний пил")).toBeTruthy();
    expect(screen.getByText("Північне сяйво")).toBeTruthy();
    expect(screen.getByText("Іній у кутах карток")).toBeTruthy();
    expect(screen.queryByText("Туман")).toBeNull();
    expect(screen.queryByText("Свічка йде за курсором")).toBeNull();
    for (const c of ["#5fe3d4", "#72f2ad", "#a891ff", "#d6e3ec"])
      expect(screen.getAllByRole("button", { name: c })).toHaveLength(2);
  });

  it("aurora and frost turn off separately without changing the rest", () => {
    appearance = { ...DEFAULT_APPEARANCE, style: "citadel", aurora: true, frost: true, particles: true };
    render(<Settings />);
    openTab(/Вигляд/);
    fireEvent.click(screen.getByText("Північне сяйво"));
    expect(setSetting.mock.calls.at(-1)![1]).toMatchObject({
      style: "citadel",
      aurora: false,
      frost: true,
      particles: true,
    });
    fireEvent.click(screen.getByText("Іній у кутах карток"));
    expect(setSetting.mock.calls.at(-1)![1]).toMatchObject({ style: "citadel", frost: false });
  });

  it("other styles have no aurora or frost controls", () => {
    appearance = { ...DEFAULT_APPEARANCE, style: "grimoire" };
    render(<Settings />);
    openTab(/Вигляд/);
    expect(screen.queryByText("Північне сяйво")).toBeNull();
    expect(screen.queryByText("Іній у кутах карток")).toBeNull();
  });
});

describe("Notifications: Ice Citadel sounds", () => {
  it("ice chimes, aurora song, ice crack and horn, pickaxe knock and ice groan are among the sounds", () => {
    render(<Settings />);
    openTab(/Сповіщення/);
    const names = Array.from((screen.getAllByRole("combobox")[0] as HTMLSelectElement).options).map(
      (o) => o.textContent,
    );
    expect(names).toEqual(
      expect.arrayContaining([
        "Крижані дзвоники",
        "Спів сяйва",
        "Тріск льоду й далекий ріг",
        "Стук кайла",
        "Стогін криги",
      ]),
    );
  });
});

describe("Appearance: Winter Forest", () => {
  it("has 'Mood' (Fog, Frost, Dusk), 'Mood by time of day', 'Fog between trees' and 'Snow'; preset accents are frost, steel, dusk, pine", () => {
    appearance = { ...DEFAULT_APPEARANCE, style: "winter", mood: "fog" };
    render(<Settings />);
    openTab(/Вигляд/);
    const mood = screen.getByRole("group", { name: "Настрій" });
    expect(Array.from(mood.querySelectorAll("button")).map((b) => b.textContent)).toEqual(["Туман", "Іній", "Сутінки"]);
    expect(mood.querySelector('[aria-pressed="true"]')?.textContent).toBe("Туман");
    expect(screen.getByText("Настрій за часом доби")).toBeTruthy();
    expect(screen.getByText("Туман між деревами")).toBeTruthy();
    expect(screen.getByText("Сніг")).toBeTruthy();
    expect(screen.queryByText("Північне сяйво")).toBeNull();
    for (const c of ["#e8edf2", "#9fb4c6", "#a9b8e6", "#9cbfae"])
      expect(screen.getAllByRole("button", { name: c })).toHaveLength(2);
  });

  it("a chosen mood is saved and turns off 'by time of day'; the toggle turns it back on", () => {
    appearance = { ...DEFAULT_APPEARANCE, style: "winter", mood: "fog", moodAuto: true };
    render(<Settings />);
    openTab(/Вигляд/);
    fireEvent.click(
      Array.from(screen.getByRole("group", { name: "Настрій" }).querySelectorAll("button")).find(
        (b) => b.textContent === "Сутінки",
      )!,
    );
    expect(setSetting.mock.calls.at(-1)![1]).toMatchObject({ style: "winter", mood: "dusk", moodAuto: false });
  });

  it("the 'Mood by time of day' toggle enables clock-driven mood changes", () => {
    appearance = { ...DEFAULT_APPEARANCE, style: "winter", mood: "frost", moodAuto: false };
    render(<Settings />);
    openTab(/Вигляд/);
    fireEvent.click(screen.getByText("Настрій за часом доби"));
    expect(setSetting.mock.calls.at(-1)![1]).toMatchObject({ style: "winter", mood: "frost", moodAuto: true });
  });

  it("other styles have no 'Mood' control", () => {
    appearance = { ...DEFAULT_APPEARANCE, style: "citadel" };
    render(<Settings />);
    openTab(/Вигляд/);
    expect(screen.queryByRole("group", { name: "Настрій" })).toBeNull();
    expect(screen.queryByText("Настрій за часом доби")).toBeNull();
  });
});

describe("Notifications: Winter Forest sounds", () => {
  it("wind gust, snow crunch with bell, and soft low bell are among the sounds", () => {
    render(<Settings />);
    openTab(/Сповіщення/);
    const names = Array.from((screen.getAllByRole("combobox")[0] as HTMLSelectElement).options).map(
      (o) => o.textContent,
    );
    expect(names).toEqual(expect.arrayContaining(["Порив вітру", "Хрускіт снігу й дзвіночок", "Тихий низький дзвін"]));
  });
});

describe("Settings on a phone after an update", () => {
  const phone = () =>
    vi.stubGlobal("matchMedia", () => ({ matches: true, addEventListener: vi.fn(), removeEventListener: vi.fn() }));
  afterEach(() => {
    vi.unstubAllGlobals();
    restore(null);
  });

  it("the restored snapshot opens the section the update was started from, once", () => {
    phone();
    restore({ settingsTab: "notifications", [OPEN_SECTION]: true });
    const first = render(<Settings />);
    expect(screen.getByRole("button", { name: "Назад" })).toBeTruthy();
    first.unmount();
    render(<Settings />);
    expect(screen.queryByRole("button", { name: "Назад" })).toBeNull();
  });
});
