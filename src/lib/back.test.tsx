// The Android system Back button: first closes whatever is open over the page, then the nested view,
// then goes to the previous page; only on the empty home page does the app minimize.
import { act, fireEvent, render, renderHook, screen } from "@testing-library/react";
import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AppProvider, useApp } from "../state/app";
import { HelpPanel } from "../components/HelpPanel";
import { Modal, usePopover } from "../components/ui";
import { BACK_HISTORY_MAX, handleBack, popPage, pushPage, useSystemBack } from "./back";

// Elements added to the document directly (not via render) are removed after each test.
const added: Element[] = [];
const add = <T extends Element>(el: T): T => {
  document.body.appendChild(el);
  added.push(el);
  return el;
};
afterEach(() => {
  added.splice(0).forEach((el) => el.remove());
});

describe("page history", () => {
  it("pushes the page we left onto the top of the stack", () => {
    expect(pushPage(["chat"], "report")).toEqual(["chat", "report"]);
  });
  it("doesn't push the same page twice in a row", () => {
    expect(pushPage(["chat", "report"], "report")).toEqual(["chat", "report"]);
  });
  it(`keeps at most ${BACK_HISTORY_MAX} pages - the oldest drop off`, () => {
    let s: number[] = [];
    for (let i = 0; i < BACK_HISTORY_MAX + 5; i++) s = pushPage(s, i);
    expect(s).toHaveLength(BACK_HISTORY_MAX);
    expect(s[0]).toBe(5);
    expect(s[s.length - 1]).toBe(BACK_HISTORY_MAX + 4);
  });
  it("pops the top page", () => {
    expect(popPage(["chat", "report"])).toEqual(["report", ["chat"]]);
    expect(popPage([])).toEqual([undefined, []]);
  });
});

describe("Back closes what's open over the page", () => {
  it("a modal dialog closes, the page doesn't change", () => {
    const close = vi.fn();
    const pageBack = vi.fn(() => true);
    render(
      <Modal title="Подія" onClose={close}>
        <input aria-label="Назва" />
      </Modal>,
    );
    expect(handleBack(pageBack)).toBe(true);
    expect(close).toHaveBeenCalledTimes(1);
    expect(pageBack).not.toHaveBeenCalled();
  });

  it("the date field's calendar in a dialog closes first, the dialog stays", () => {
    const close = vi.fn();
    render(
      <Modal title="Подія" onClose={close}>
        <input aria-label="Назва" />
      </Modal>,
    );
    const pop = document.createElement("div");
    pop.setAttribute("data-esc-first", "");
    add(pop);
    const onKey = vi.fn((e: KeyboardEvent) => {
      if (e.key === "Escape") pop.remove();
    });
    document.addEventListener("keydown", onKey);
    expect(handleBack(() => false)).toBe(true);
    document.removeEventListener("keydown", onKey);
    expect(pop.isConnected).toBe(false);
    expect(close).not.toHaveBeenCalled();
  });

  it("a popup menu closes with the same Esc as on desktop", () => {
    function Menu() {
      const { open, setOpen, ref } = usePopover();
      return (
        <div ref={ref}>
          <button onClick={() => setOpen(true)}>Меню</button>
          {open && (
            <div className="popover" role="menu">
              пункти
            </div>
          )}
        </div>
      );
    }
    render(<Menu />);
    fireEvent.click(screen.getByText("Меню"));
    expect(screen.getByRole("menu")).toBeInTheDocument();
    act(() => {
      expect(handleBack(() => false)).toBe(true);
    });
    expect(screen.queryByRole("menu")).toBeNull();
  });

  it("search suggestions receive Esc in their own field (not the whole document)", () => {
    function Search() {
      const [q, setQ] = useState("рах");
      return (
        <div>
          <input
            aria-label="Пошук"
            role="combobox"
            aria-controls="hits"
            aria-expanded
            value={q}
            onChange={(e) => setQ(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Escape") setQ("");
            }}
          />
          {q && (
            <div id="hits" className="popover" role="listbox">
              знайдено
            </div>
          )}
        </div>
      );
    }
    render(<Search />);
    screen.getByRole("combobox").focus();
    act(() => {
      expect(handleBack(() => false)).toBe(true);
    });
    expect(screen.queryByRole("listbox")).toBeNull();
  });

  it("the help panel closes via its own button", () => {
    const close = vi.fn();
    render(<HelpPanel page="chat" onClose={close} />);
    expect(handleBack(() => true)).toBe(true);
    expect(close).toHaveBeenCalledTimes(1);
  });

  it("a popup that didn't close the first time doesn't hold Back forever", () => {
    const stuck = document.createElement("div");
    stuck.className = "popover";
    add(stuck);
    const pageBack = vi.fn(() => true);
    expect(handleBack(pageBack)).toBe(true);
    expect(pageBack).not.toHaveBeenCalled();
    expect(handleBack(pageBack)).toBe(true);
    expect(pageBack).toHaveBeenCalledTimes(1);
  });
});

describe("Back in a nested phone view", () => {
  it("clicks the page's visible back button (note -> list)", () => {
    const back = vi.fn();
    const pageBack = vi.fn(() => true);
    render(
      <button data-back onClick={back}>
        Назад
      </button>,
    );
    expect(handleBack(pageBack)).toBe(true);
    expect(back).toHaveBeenCalledTimes(1);
    expect(pageBack).not.toHaveBeenCalled();
  });
  it("a hidden back button doesn't count", () => {
    const back = vi.fn();
    const pageBack = vi.fn(() => true);
    render(
      <div hidden>
        <button data-back onClick={back}>
          Назад
        </button>
      </div>,
    );
    expect(handleBack(pageBack)).toBe(true);
    expect(back).not.toHaveBeenCalled();
    expect(pageBack).toHaveBeenCalledTimes(1);
  });
});

describe("Back between pages", () => {
  it("nothing open - page history decides", () => {
    expect(handleBack(() => true)).toBe(true);
    expect(handleBack(() => false)).toBe(false);
  });
  it("an internal failure means not handled (Android minimizes the app), not an exception", () => {
    expect(
      handleBack(() => {
        throw new Error("x");
      }),
    ).toBe(false);
  });

  it("returns to the previous page, without history to home, on home hands over to Android", () => {
    const { result } = renderHook(() => useApp(), { wrapper: AppProvider });
    expect(result.current.page).toBe("chat");
    act(() => result.current.setPage("report"));
    act(() => result.current.setPage("notes"));
    act(() => result.current.setPage("notes"));
    let r = false;
    act(() => {
      r = result.current.pageBack();
    });
    expect(r).toBe(true);
    expect(result.current.page).toBe("report");
    act(() => {
      r = result.current.pageBack();
    });
    expect(result.current.page).toBe("chat");
    act(() => {
      r = result.current.pageBack();
    });
    expect(r).toBe(false);
    expect(result.current.page).toBe("chat");
  });
  it("going back isn't recorded in history - Back doesn't loop", () => {
    const { result } = renderHook(() => useApp(), { wrapper: AppProvider });
    act(() => result.current.setPage("report"));
    act(() => result.current.setPage("stats"));
    act(() => {
      result.current.pageBack();
    });
    act(() => {
      result.current.pageBack();
    });
    expect(result.current.page).toBe("chat");
  });
});

describe("Android bridge (window.__wfBack)", () => {
  it("on Android the function exists while mounted and returns true/false", () => {
    const pageBack = vi.fn(() => false);
    const { unmount } = renderHook(() => useSystemBack(true, pageBack));
    expect(window.__wfBack?.()).toBe(false);
    unmount();
    expect(window.__wfBack).toBeUndefined();
  });
  it("on desktop nothing is installed", () => {
    renderHook(() => useSystemBack(false, () => true));
    expect(window.__wfBack).toBeUndefined();
  });
});
