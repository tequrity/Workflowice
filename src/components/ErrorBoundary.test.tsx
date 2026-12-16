import "@testing-library/jest-dom/vitest";
import { fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const uiError = vi.fn(() => Promise.resolve());
vi.mock("../api", () => ({ api: { uiError } }));
vi.mock("@tauri-apps/api/core", () => ({ isTauri: () => true }));
const { ErrorBoundary, safeDetails } = await import("./ErrorBoundary");

let broken = true;
function Fragile() {
  if (broken) throw new TypeError("секретний текст запису людини");
  return <p>Сторінка працює</p>;
}

beforeEach(() => {
  broken = true;
  uiError.mockClear();
  // React prints the failed render to the console, which is only noise here.
  vi.spyOn(console, "error").mockImplementation(() => {});
});
afterEach(() => vi.restoreAllMocks());

describe("page error boundary", () => {
  it("replaces a crashed page with a clear message and two buttons", () => {
    render(
      <ErrorBoundary scope="page">
        <Fragile />
      </ErrorBoundary>,
    );
    expect(screen.getByText("Ця сторінка не відобразилась через помилку. Ваші записи на місці.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Спробувати ще раз" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Перезавантажити програму" })).toBeInTheDocument();
  });

  it("Try again shows the page again once the error is gone", () => {
    render(
      <ErrorBoundary scope="page">
        <Fragile />
      </ErrorBoundary>,
    );
    broken = false;
    fireEvent.click(screen.getByRole("button", { name: "Спробувати ще раз" }));
    expect(screen.getByText("Сторінка працює")).toBeInTheDocument();
  });

  it("changing the key (another page) resets the error", () => {
    const { rerender } = render(
      <ErrorBoundary scope="page" resetKey="chat">
        <Fragile />
      </ErrorBoundary>,
    );
    broken = false;
    rerender(
      <ErrorBoundary scope="page" resetKey="report">
        <Fragile />
      </ErrorBoundary>,
    );
    expect(screen.getByText("Сторінка працює")).toBeInTheDocument();
  });

  it("Reload app reloads the window", () => {
    const reload = vi.fn();
    vi.spyOn(window, "location", "get").mockReturnValue({ ...window.location, reload } as Location);
    render(
      <ErrorBoundary scope="page">
        <Fragile />
      </ErrorBoundary>,
    );
    fireEvent.click(screen.getByRole("button", { name: "Перезавантажити програму" }));
    expect(reload).toHaveBeenCalled();
  });

  it("Details show the error name and component stack, without the error message (it may contain user data)", () => {
    const { container } = render(
      <ErrorBoundary scope="page">
        <Fragile />
      </ErrorBoundary>,
    );
    const details = container.querySelector("details")!;
    expect(details).not.toHaveAttribute("open");
    expect(details.textContent).toContain("TypeError");
    expect(details.textContent).toContain("Fragile");
    expect(details.textContent).not.toContain("секретний");
  });

  it("writes only the error name and component stack to the app log", () => {
    render(
      <ErrorBoundary scope="page">
        <Fragile />
      </ErrorBoundary>,
    );
    expect(uiError).toHaveBeenCalledTimes(1);
    const [name, stack] = uiError.mock.calls[0] as unknown as [string, string];
    expect(name).toBe("TypeError");
    expect(stack).toContain("Fragile");
    expect(JSON.stringify(uiError.mock.calls)).not.toContain("секретний");
  });

  it("the root boundary shows its own full-screen message", () => {
    document.documentElement.lang = "uk";
    render(
      <ErrorBoundary scope="root">
        <Fragile />
      </ErrorBoundary>,
    );
    expect(screen.getByText("Програма не відобразилась через помилку. Ваші записи на місці.")).toBeInTheDocument();
  });

  it("the root boundary outside the i18n provider takes the language from the document", () => {
    document.documentElement.lang = "en";
    render(
      <ErrorBoundary scope="root">
        <Fragile />
      </ErrorBoundary>,
    );
    expect(screen.getByRole("button", { name: "Reload the app" })).toBeInTheDocument();
    document.documentElement.lang = "";
  });
});

describe("safe error details", () => {
  it("name is letters and digits only; an unknown value becomes Error", () => {
    expect(safeDetails(new RangeError("x"), "").name).toBe("RangeError");
    expect(safeDetails("рядок із даними", "").name).toBe("Error");
    expect(safeDetails({ name: "Bad<script>" }, "").name).toBe("Badscript");
  });
});

describe("root boundary theme", () => {
  // jsdom has no matchMedia, so we stub "system is dark".
  const dark = (q: string) =>
    ({
      matches: q.includes("dark"),
      media: q,
      addEventListener() {},
      removeEventListener() {},
    }) as unknown as MediaQueryList;
  beforeEach(() => {
    window.matchMedia = vi.fn(dark);
  });
  afterEach(() => {
    delete document.documentElement.dataset.mode;
    delete (window as { matchMedia?: unknown }).matchMedia;
  });

  it("the app crashed before applying a theme: the system theme (dark) is used", () => {
    delete document.documentElement.dataset.mode;
    render(
      <ErrorBoundary scope="root">
        <Fragile />
      </ErrorBoundary>,
    );
    expect(document.documentElement.dataset.mode).toBe("dark");
  });

  it("a theme already applied is left untouched", () => {
    document.documentElement.dataset.mode = "light";
    render(
      <ErrorBoundary scope="root">
        <Fragile />
      </ErrorBoundary>,
    );
    expect(document.documentElement.dataset.mode).toBe("light");
  });
});

describe("page boundary inside the layout", () => {
  it("the page's top card (title and help) stays above the explanation", () => {
    render(
      <ErrorBoundary
        scope="page"
        head={
          <header className="topbar">
            <h1>Налаштування</h1>
          </header>
        }
      >
        <Fragile />
      </ErrorBoundary>,
    );
    expect(screen.getByRole("heading", { name: "Налаштування" })).toBeInTheDocument();
    expect(screen.getByText("Ця сторінка не відобразилась через помилку. Ваші записи на місці.")).toBeInTheDocument();
  });
});
