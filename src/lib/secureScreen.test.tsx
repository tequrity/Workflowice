import { act, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { AWAY, useSecureScreen } from "./secureScreen";

const set = vi.fn<(on: boolean) => boolean>();
function Private() {
  return useSecureScreen() ? <p>розмова</p> : null;
}
const visibility = (v: DocumentVisibilityState) => {
  vi.spyOn(document, "visibilityState", "get").mockReturnValue(v);
  document.dispatchEvent(new Event("visibilitychange"));
};
const away = () => document.documentElement.classList.contains(AWAY);

beforeEach(() => {
  vi.useFakeTimers();
  set.mockReset().mockReturnValue(true);
  window.WfSecure = { set };
});
afterEach(() => {
  vi.runAllTimers();
  vi.useRealTimers();
  vi.restoreAllMocks();
  delete window.WfSecure;
});

describe("a private screen", () => {
  it("is drawn only after the window is protected", () => {
    set.mockImplementation(() => {
      expect(screen.queryByText("розмова")).toBeNull();
      return true;
    });
    render(<Private />);
    expect(set).toHaveBeenCalledWith(true);
    expect(screen.getByText("розмова")).toBeTruthy();
  });

  it("stays empty while Android can't protect the window", () => {
    set.mockReturnValue(false);
    render(<Private />);
    expect(screen.queryByText("розмова")).toBeNull();
    set.mockReturnValue(true);
    act(() => void vi.advanceTimersByTime(600));
    expect(screen.getByText("розмова")).toBeTruthy();
  });

  it("opens the window again only when the last one has been off the screen for a moment", () => {
    const a = render(<Private />);
    const b = render(<Private />);
    a.unmount();
    act(() => void vi.runAllTimers());
    expect(set).not.toHaveBeenCalledWith(false);
    b.unmount();
    expect(set).not.toHaveBeenCalledWith(false);
    act(() => void vi.runAllTimers());
    expect(set).toHaveBeenLastCalledWith(false);
  });

  it("moving from one private screen to another never opens the window", () => {
    render(<Private />).unmount();
    render(<Private />);
    act(() => void vi.runAllTimers());
    expect(set).not.toHaveBeenCalledWith(false);
  });

  it("hides the page while the app is in the background, and only while private", () => {
    const r = render(<Private />);
    act(() => visibility("hidden"));
    expect(away()).toBe(true);
    act(() => visibility("visible"));
    expect(away()).toBe(false);
    r.unmount();
    act(() => void vi.runAllTimers());
    act(() => visibility("hidden"));
    expect(away()).toBe(false);
  });

  it("needs nothing on a computer", () => {
    delete window.WfSecure;
    render(<Private />);
    expect(screen.getByText("розмова")).toBeTruthy();
  });
});
