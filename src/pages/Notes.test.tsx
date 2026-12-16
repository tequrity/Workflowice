import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { NoteNode } from "../api";

const node = (id: string, title: string, extra: Partial<NoteNode> = {}): NoteNode =>
  ({
    id,
    parentId: null,
    kind: "note",
    title,
    icon: null,
    favorite: false,
    deletedAt: null,
    sort: 0,
    ...extra,
  }) as unknown as NoteNode;

const state = { nodes: [] as NoteNode[] };
const app = {
  rev: {},
  bump: vi.fn(),
  fail: vi.fn(),
  toast: vi.fn(),
  openNote: null as string | null,
  setOpenNote: vi.fn((id: string | null) => {
    app.openNote = id;
  }),
  settings: {} as Record<string, unknown>,
  setSetting: vi.fn(async () => {}),
  setPage: vi.fn(),
};
vi.mock("../state/app", () => ({ useApp: () => app }));
const api = {
  inboxTake: vi.fn(async () => 0),
  notes: vi.fn(async () => ({ nodes: state.nodes, storage: {} })),
  note: vi.fn(async (id: string) => ({ ...state.nodes.find((n) => n.id === id)!, body: "текст шаблону" })),
  createNote: vi.fn(async (parent: string | null, kind: string, title: string) => {
    const n = node(`n${state.nodes.length + 1}`, title, { parentId: parent, kind } as Partial<NoteNode>);
    state.nodes = [...state.nodes, n];
    return n;
  }),
  noteIcon: vi.fn(async () => {}),
  backlinks: vi.fn(async () => []),
  saveNote: vi.fn(async (id: string, title: string) => node(id, title)),
  relinkNote: vi.fn(async () => 0),
  trashNote: vi.fn(async () => {}),
  restoreNote: vi.fn(async () => {}),
};
vi.mock("../api", async (orig) => ({ ...(await orig<typeof import("../api")>()), api }));
vi.mock("../layout/Shell", () => ({
  TopBar: ({ children }: { children?: React.ReactNode }) => <header>{children}</header>,
}));
vi.mock("../lib/platform", () => ({ useNarrow: () => false }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

const { default: Notes } = await import("./Notes");

beforeEach(() => {
  vi.clearAllMocks();
  state.nodes = [];
  app.openNote = null;
});

describe("notes page", () => {
  it('"New note" puts the caret in the title with the placeholder title selected, so typing replaces it', async () => {
    const { rerender } = render(<Notes />);
    await waitFor(() => expect(api.notes).toHaveBeenCalled());
    fireEvent.click(screen.getAllByRole("button", { name: /Нова нотатка/ })[0]);
    await waitFor(() => expect(app.setOpenNote).toHaveBeenCalledWith("n1"));
    rerender(<Notes />);
    const title = (await screen.findByRole("textbox", { name: "Назва нотатки" })) as HTMLInputElement;
    await waitFor(() => expect(document.activeElement).toBe(title));
    expect(title.selectionStart).toBe(0);
    expect(title.selectionEnd).toBe(title.value.length);
  });

  it("the trash counter counts trash items, not all nested notes", async () => {
    state.nodes = [
      node("f", "Тека", { kind: "folder", deletedAt: 5 } as Partial<NoteNode>),
      node("a", "А", { parentId: "f", deletedAt: 5 }),
      node("b", "Б", { parentId: "f", deletedAt: 5 }),
    ];
    render(<Notes />);
    const trash = await screen.findByRole("button", { name: /Кошик/ });
    await waitFor(() => expect(trash.textContent).toMatch(/1$/));
  });

  it("a note from a template without {{date}} does not reuse the template title, or [[links]] would point to the wrong note", async () => {
    state.nodes = [
      node("t", "Шаблони", { kind: "folder" } as Partial<NoteNode>),
      node("m", "Нарада", { parentId: "t" }),
    ];
    render(<Notes />);
    fireEvent.click(await screen.findByRole("button", { name: /З шаблону/ }));
    const dialog = await screen.findByRole("dialog");
    fireEvent.click(
      Array.from(dialog.querySelectorAll("button.menu-item")).find((b) =>
        b.textContent?.includes("Нарада"),
      ) as HTMLElement,
    );
    await waitFor(() => expect(api.createNote).toHaveBeenCalled());
    const title = api.createNote.mock.calls[0][2];
    expect(title).not.toBe("Нарада");
    expect(title).toMatch(/^Нарада \d{4}-\d{2}-\d{2}$/);
  });

  it('the "Moved to trash" toast has an Undo that restores the note', async () => {
    state.nodes = [node("n1", "План")];
    render(<Notes />);
    fireEvent.contextMenu(await screen.findByText("План"));
    fireEvent.click(await screen.findByRole("menuitem", { name: /У кошик/ }));
    fireEvent.click(await screen.findByRole("button", { name: "У кошик" }));
    await waitFor(() => expect(app.toast).toHaveBeenCalled());
    const [, , action] = app.toast.mock.calls.at(-1) as unknown as [string, string, { label: string; run: () => void }];
    expect(action.label).toBe("Скасувати");
    action.run();
    expect(api.restoreNote).toHaveBeenCalledWith("n1");
  });
});

describe("note changed on disk", () => {
  const v = (body: string) => ({ title: "План", body });
  it("our own in-flight save is not an external change", async () => {
    const { diskChange } = await import("./Notes");
    expect(diskChange(v("нове"), v("старе"), v("нове"), true)).toBe("same");
  });
  it("a real external change: ask if there are unsaved edits, otherwise apply it", async () => {
    const { diskChange } = await import("./Notes");
    expect(diskChange(v("з телефона"), v("старе"), v("нове"), true)).toBe("conflict");
    expect(diskChange(v("з телефона"), v("старе"), null, false)).toBe("apply");
    expect(diskChange(v("старе"), v("старе"), null, true)).toBe("same");
  });
});
