import { render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const app = {
  day: "2026-12-06",
  rev: {},
  bump: vi.fn(),
  toast: vi.fn(),
  fail: vi.fn(),
  settings: {} as Record<string, unknown>,
  setSetting: vi.fn(),
  helpOpen: false,
};
vi.mock("../state/app", () => ({ useApp: () => app }));
const api = {
  report: vi.fn<(day: string) => Promise<{ content: string; updatedAt: number | null }>>(async () => ({
    content: "",
    updatedAt: null,
  })),
  composeReport: vi.fn(async () => ""),
  reportForClipboard: vi.fn(async () => ""),
  exportReport: vi.fn(async () => "/tmp/x.md"),
};
vi.mock("../api", () => ({ api, fileUrl: (s: string) => s }));
vi.mock("../layout/Shell", () => ({
  TopBar: ({ children }: { children?: React.ReactNode }) => <header>{children}</header>,
  useReportTabName: () => "Звіт",
}));

const { default: Report } = await import("./Report");

beforeEach(() => vi.clearAllMocks());

describe("empty report", () => {
  it("Copy and Export are disabled with an explanation instead of 'Copied' and an empty .md", async () => {
    render(<Report />);
    await waitFor(() => expect(api.composeReport).toHaveBeenCalled());
    await screen.findByText(/звіту ще немає/);
    const copy = screen.getByRole("button", { name: "Копіювати звіт" }) as HTMLButtonElement;
    const exp = screen.getByRole("button", { name: "Експорт у .md" }) as HTMLButtonElement;
    expect(copy.disabled).toBe(true);
    expect(exp.disabled).toBe(true);
    expect(copy.title).toMatch(/порожній/);
  });

  it("with content the buttons are enabled", async () => {
    api.composeReport.mockResolvedValueOnce("- Birthday cake");
    render(<Report />);
    await screen.findByText("Birthday cake");
    expect((screen.getByRole("button", { name: "Копіювати звіт" }) as HTMLButtonElement).disabled).toBe(false);
  });
});

describe("on a phone", () => {
  it("every button is an icon with a name, and details are switched by one of them", async () => {
    vi.stubGlobal("matchMedia", () => ({ matches: true, addEventListener() {}, removeEventListener() {} }));
    api.composeReport.mockResolvedValueOnce("- Birthday cake");
    const { container } = render(<Report />);
    await screen.findByText("Birthday cake");
    const buttons = [...container.querySelectorAll("header button")];
    expect(buttons).toHaveLength(7);
    for (const b of buttons) expect([b.textContent, !!b.getAttribute("aria-label")]).toEqual(["", true]);
    screen.getByRole("button", { name: "Показати деталі", pressed: false }).click();
    expect(app.setSetting).toHaveBeenCalledWith("reportDetails", true);
    vi.unstubAllGlobals();
  });
});

describe("report loading", () => {
  it("on failure editing is disabled instead of an empty editor that would overwrite the report via autosave", async () => {
    api.report.mockRejectedValueOnce(new Error("база зайнята"));
    render(<Report />);
    await waitFor(() => expect(app.fail).toHaveBeenCalled());
    expect((screen.getByRole("button", { name: /Редагувати/ }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("a late response for the previous day does not replace the current day's report", async () => {
    let late!: (v: { content: string; updatedAt: number | null }) => void;
    api.report.mockImplementationOnce(() => new Promise((r) => (late = r)));
    const { rerender } = render(<Report />);
    app.day = "2026-12-07";
    rerender(<Report />);
    await waitFor(() => expect(api.report).toHaveBeenCalledWith("2026-12-07"));
    late({ content: "звіт шостого", updatedAt: Date.UTC(2026, 11, 6, 18) });
    await new Promise((r) => setTimeout(r, 20));
    expect(screen.queryByText(/Збережено/)).toBeNull();
    app.day = "2026-12-06";
  });
});

describe("image in the report editor", () => {
  it("is inserted next to the selected image rather than replacing it, and where it was dropped", async () => {
    const { Editor } = await import("@tiptap/core");
    const { NodeSelection } = await import("@tiptap/pm/state");
    const { default: StarterKit } = await import("@tiptap/starter-kit");
    const { default: Image } = await import("@tiptap/extension-image");
    const { insertImageAt } = await import("./Report");
    const ed = new Editor({ extensions: [StarterKit, Image], content: '<img src="wffile://localhost/a"><p>текст</p>' });
    ed.commands.command(({ tr }) => {
      tr.setSelection(NodeSelection.create(tr.doc, 0));
      return true;
    });
    insertImageAt(ed, "wffile://localhost/b", "b");
    const srcs = () => [...ed.getHTML().matchAll(/src="([^"]+)"/g)].map((m) => m[1]);
    expect(srcs()).toEqual(["wffile://localhost/a", "wffile://localhost/b"]);
    insertImageAt(ed, "wffile://localhost/c", "c", 0);
    expect(srcs()[0]).toBe("wffile://localhost/c");
    ed.destroy();
  });
});
