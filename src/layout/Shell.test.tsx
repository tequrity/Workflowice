import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { DEFAULT_APPEARANCE, type Appearance } from "../theme/tokens";

const setSetting = vi.fn(() => Promise.resolve());
let app: { settings: Record<string, unknown>; appearance: Appearance; page?: string };
vi.mock("../state/app", () => ({
  useApp: () => ({
    ...app,
    page: app.page ?? "chat",
    setPage: vi.fn(),
    helpOpen: false,
    setHelpOpen: vi.fn(),
    setSetting,
    fail: vi.fn(),
  }),
}));
vi.mock("../components/Calendar", () => ({ Calendar: () => null }));
vi.mock("../components/DayPanel", () => ({ DayPanel: () => null }));
vi.mock("../components/HelpPanel", () => ({ HelpPanel: () => null }));
vi.mock("../components/Profiles", () => ({ ProfileMenu: () => null }));
vi.mock("../lib/flowBadge", () => ({ useFlowBadge: () => ({ waiting: 0, failed: false }) }));
const { Shell, TopBar, navFor } = await import("./Shell");

beforeEach(() => {
  setSetting.mockClear();
  app = { settings: {}, appearance: { ...DEFAULT_APPEARANCE, theme: "light" } };
});

describe("window frame", () => {
  it("the section bar shows icons only by default; the arrow shows labels and remembers the choice", () => {
    const { container } = render(
      <Shell onSwitch={vi.fn()} onAdd={vi.fn()}>
        x
      </Shell>,
    );
    expect(container.querySelector(".shell")?.classList.contains("nav-wide")).toBe(false);
    fireEvent.click(screen.getByRole("button", { name: "Показати назви розділів" }));
    expect(setSetting).toHaveBeenCalledWith("navWide", true);
  });

  it("with labels — the arrow collapses the bar back", () => {
    app.settings = { navWide: true };
    const { container } = render(
      <Shell onSwitch={vi.fn()} onAdd={vi.fn()}>
        x
      </Shell>,
    );
    expect(container.querySelector(".shell")?.classList.contains("nav-wide")).toBe(true);
    fireEvent.click(screen.getByRole("button", { name: "Лише іконки" }));
    expect(setSetting).toHaveBeenCalledWith("navWide", false);
  });

  it("top card: title with a subtitle and a toggle to the opposite theme", () => {
    render(<TopBar title="Workflowice" sub="Claude Code · ~/p" />);
    expect(screen.getByRole("heading", { name: "Workflowice" })).toBeTruthy();
    expect(screen.getByText("Claude Code · ~/p")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Перемкнути на темну тему" }));
    expect(setSetting).toHaveBeenCalledWith("appearance", expect.objectContaining({ theme: "dark" }));
  });

  it('"Match system" with a dark system switches to light', () => {
    // jsdom has no matchMedia — the system is "dark".
    window.matchMedia = vi.fn(() => ({ matches: true }) as MediaQueryList);
    app.appearance = { ...DEFAULT_APPEARANCE, theme: "system" };
    render(<TopBar title="Чат" />);
    fireEvent.click(screen.getByRole("button", { name: "Перемкнути на світлу тему" }));
    expect(setSetting).toHaveBeenCalledWith("appearance", expect.objectContaining({ theme: "light" }));
    delete (window as { matchMedia?: unknown }).matchMedia;
  });

  it("the theme button changes the theme on the page immediately, before React re-renders", () => {
    const setStateDuringClick: string[] = [];
    setSetting.mockImplementationOnce(() => {
      setStateDuringClick.push(document.documentElement.dataset.mode ?? "");
      return Promise.resolve();
    });
    document.documentElement.dataset.mode = "light";
    render(<TopBar title="Чат" />);
    fireEvent.click(screen.getByRole("button", { name: "Перемкнути на темну тему" }));
    expect(document.documentElement.dataset.mode).toBe("dark");
    expect(setStateDuringClick).toEqual(["dark"]);
  });
});

describe("sections on the phone", () => {
  it("Android has Flow in the bar, and Stats and Settings under More", () => {
    const { shown, more } = navFor(true);
    expect(shown.map((n) => n.page)).toEqual(["chat", "report", "processes", "planner", "notes", "flow"]);
    expect(more.map((n) => n.page)).toEqual(["stats", "settings"]);
  });
  it("desktop shows every section and has nothing under More", () => {
    const { shown, more } = navFor(false);
    expect(shown.map((n) => n.page)).toEqual(expect.arrayContaining(["flow", "stats", "settings"]));
    expect(more).toEqual([]);
  });
});

describe("TopBar: page actions", () => {
  it("actions are in a separate block so they become a second row on the phone", () => {
    app = { settings: {}, appearance: DEFAULT_APPEARANCE };
    render(
      <TopBar title="Звіт">
        <button>Дія</button>
      </TopBar>,
    );
    expect(screen.getByRole("button", { name: "Дія" }).parentElement?.className).toBe("topbar-actions");
  });
  it("no block without actions", () => {
    app = { settings: {}, appearance: DEFAULT_APPEARANCE };
    const { container } = render(<TopBar title="Звіт" />);
    expect(container.querySelector(".topbar-actions")).toBeNull();
  });
});

describe("a crashed page keeps the frame alive", () => {
  let broken = true;
  function Fragile() {
    if (broken) throw new Error("render failure");
    return <p>Сторінка працює</p>;
  }
  beforeEach(() => {
    broken = true;
    vi.spyOn(console, "error").mockImplementation(() => {});
  });

  it("the page is replaced by a message, and the section bar stays and works", () => {
    render(
      <Shell onSwitch={vi.fn()} onAdd={vi.fn()}>
        <Fragile />
      </Shell>,
    );
    expect(screen.getByText("Ця сторінка не відобразилась через помилку. Ваші записи на місці.")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Звіт" })).toBeTruthy();
    expect(screen.getByRole("navigation")).toBeTruthy();
  });

  it("navigating to another page clears the message", () => {
    app.page = "chat";
    const { rerender } = render(
      <Shell onSwitch={vi.fn()} onAdd={vi.fn()}>
        <Fragile />
      </Shell>,
    );
    broken = false;
    app.page = "report";
    rerender(
      <Shell onSwitch={vi.fn()} onAdd={vi.fn()}>
        <Fragile />
      </Shell>,
    );
    expect(screen.getByText("Сторінка працює")).toBeTruthy();
    expect(screen.queryByText("Ця сторінка не відобразилась через помилку. Ваші записи на місці.")).toBeNull();
  });
});
