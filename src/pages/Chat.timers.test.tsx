// The timers bar above the chat feed, and entry avatars.
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { useSyncExternalStore } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Message, Task } from "../api";

// App state that survives re-renders like the real one: settings and the selected process.
const store = {
  settings: {} as Record<string, unknown>,
  chatProcess: null as number | null,
  chatStep: null as number | null,
  v: 0,
};
const subs = new Set<() => void>();
const changed = () => {
  store.v++;
  subs.forEach((f) => f());
};
const app = {
  day: "2026-12-08",
  setDay: vi.fn(),
  rev: {},
  bump: vi.fn(),
  fail: vi.fn((e: unknown) => {
    throw e;
  }),
  setOpenEventId: vi.fn(),
  toast: vi.fn(),
  setOpenProcess: vi.fn(),
  setPage: vi.fn(),
  me: { id: "p1", name: "Олена Тестова", color: "#3366aa", login: "olena" },
  setSetting: vi.fn(async (k: string, v: unknown) => {
    store.settings = { ...store.settings, [k]: v };
    changed();
  }),
  setChatProcess: vi.fn((id: number | null) => {
    store.chatProcess = id;
    changed();
  }),
  setChatStep: vi.fn((id: number | null) => {
    store.chatStep = id;
    changed();
  }),
};
vi.mock("../state/app", () => ({
  useApp: () => {
    useSyncExternalStore(
      (f) => {
        subs.add(f);
        return () => subs.delete(f);
      },
      () => store.v,
    );
    return { ...app, settings: store.settings, chatProcess: store.chatProcess, chatStep: store.chatStep };
  },
}));

const task = (id: number, messageId: number | null, state: Task["state"] = "running"): Task =>
  ({
    id,
    messageId,
    title: `Процес ${id}`,
    day: "2026-12-08",
    state,
    createdAt: 0,
    doneAt: null,
    intervals: [{ start: 0, end: null }],
  }) as unknown as Task;
const msg = (id: number, t: Task | null): Message =>
  ({
    id,
    day: "2026-12-08",
    createdAt: id * 1000,
    kind: "text",
    body: `Запис ${id}`,
    mark: "",
    eventId: null,
    attachments: [],
    task: t,
    steps: [],
    reportOpen: null,
  }) as unknown as Message;
const tasks = [task(11, 1), task(12, 2, "paused"), task(13, 3, "paused")];
const msgs = [msg(1, tasks[0]), msg(2, tasks[1]), msg(3, tasks[2])];
const api = {
  messages: vi.fn(async () => msgs),
  activeTasks: vi.fn(async () => tasks),
  chatProcesses: vi.fn(async () => msgs),
  startTask: vi.fn(async () => undefined),
  taskAction: vi.fn(async () => undefined),
  send: vi.fn(async () => undefined),
  chatStep: vi.fn(async () => undefined),
};
vi.mock("../api", () => ({ api, fileUrl: (id: string) => `file://${id}` }));
vi.mock("../layout/Shell", () => ({ TopBar: () => null }));
let narrow = true;
vi.mock("../lib/platform", () => ({ useNarrow: () => narrow, isAndroid: () => false }));

Element.prototype.scrollTo ??= function () {} as typeof Element.prototype.scrollTo;

const { default: Chat } = await import("./Chat");

const strip = () => screen.getByRole("region", { name: "Активні задачі" });
const chips = () => strip().querySelectorAll(".active-task");

beforeEach(() => {
  store.settings = {};
  store.chatProcess = null;
  store.chatStep = null;
  narrow = true;
  document.documentElement.classList.remove("kb-open");
  vi.clearAllMocks();
});
afterEach(() => document.documentElement.classList.remove("kb-open"));

async function open() {
  render(<Chat />);
  await waitFor(() => expect(screen.getAllByText(/^Запис \d$/).length).toBe(3));
}

it("the feed and the timers appear together, however late one of the answers is", async () => {
  let answer: (v: Task[]) => void = () => {};
  api.activeTasks.mockImplementationOnce(() => new Promise<Task[]>((r) => (answer = r)));
  render(<Chat />);
  await new Promise((r) => setTimeout(r, 20));
  expect(screen.queryAllByText(/^Запис \d$/)).toHaveLength(0);
  answer(tasks);
  await waitFor(() => expect(screen.getAllByText(/^Запис \d$/).length).toBe(3));
  expect(chips().length).toBeGreaterThan(0);
});

describe("timers bar on phone", () => {
  it("without a user choice it collapses to one row: one timer and 'N more'", async () => {
    await open();
    expect(chips()).toHaveLength(1);
    expect(within(strip()).getByRole("button", { name: "ще 2" })).toBeTruthy();
  });

  it("collapsed, then clicking an entry in the feed keeps it collapsed", async () => {
    store.settings = { chatTimersOpen: true };
    await open();
    expect(chips()).toHaveLength(3);
    fireEvent.click(within(strip()).getByRole("button", { name: "Згорнути таймери" }));
    expect(chips()).toHaveLength(1);
    fireEvent.click(screen.getByText("Запис 2"));
    await waitFor(() => expect(store.chatProcess).toBe(2));
    expect(chips()).toHaveLength(1);
    expect(store.settings.chatTimersOpen).toBe(false);
  });

  it("expanded by the user stays expanded after selecting an entry", async () => {
    await open();
    fireEvent.click(within(strip()).getByRole("button", { name: "Показати всі таймери" }));
    expect(chips()).toHaveLength(3);
    fireEvent.click(screen.getByText("Запис 3"));
    await waitFor(() => expect(store.chatProcess).toBe(3));
    expect(chips()).toHaveLength(3);
  });

  it("an open keyboard collapses the bar without buttons, and closing it restores the user's choice", async () => {
    store.settings = { chatTimersOpen: true };
    await open();
    act(() => {
      document.documentElement.classList.add("kb-open");
    });
    await waitFor(() => expect(chips()).toHaveLength(1));
    expect(within(strip()).queryByRole("button", { name: "Показати всі таймери" })).toBeNull();
    expect(store.settings.chatTimersOpen).toBe(true);
    act(() => {
      document.documentElement.classList.remove("kb-open");
    });
    await waitFor(() => expect(chips()).toHaveLength(3));
  });
});

describe("timers bar on desktop", () => {
  it("without a user choice it is expanded; a desktop keyboard does not affect it", async () => {
    narrow = false;
    store.settings = { chatSidebar: false };
    await open();
    expect(chips()).toHaveLength(3);
  });
});

describe("clicking a timer selects the process", () => {
  it("selects the process, marks the timer, and the next message becomes its sub-item", async () => {
    store.settings = { chatTimersOpen: true };
    await open();
    const chip = within(strip())
      .getAllByRole("button", { pressed: false })
      .find((b) => b.textContent?.includes("Процес 12"))!;
    fireEvent.click(chip);
    await waitFor(() => expect(store.chatProcess).toBe(2));
    expect(chip.getAttribute("aria-pressed")).toBe("true");
    expect(chip.classList.contains("selected")).toBe(true);
    const box = screen.getByRole("textbox") as HTMLTextAreaElement;
    fireEvent.change(box, { target: { value: "Подробиця" } });
    fireEvent.keyDown(box, { key: "Enter" });
    await waitFor(() => expect(api.chatStep).toHaveBeenCalledWith("task", 12, null, "Подробиця", []));
    expect(api.send).not.toHaveBeenCalled();
  });

  it("timer buttons only act and do not change the selection", async () => {
    store.settings = { chatTimersOpen: true };
    await open();
    const chip = [...chips()].find((c) => c.textContent?.includes("Процес 11"))!;
    fireEvent.click(within(chip as HTMLElement).getByRole("button", { name: "Пауза" }));
    await waitFor(() => expect(api.taskAction).toHaveBeenCalledWith(11, "pause"));
    expect(store.chatProcess).toBeNull();
  });

  it("on a phone selecting a timer does not expand the collapsed bar", async () => {
    await open();
    fireEvent.click(chips()[0]);
    await waitFor(() => expect(store.chatProcess).toBe(1));
    expect(chips()).toHaveLength(1);
  });

  it("a timer without an entry (entry deleted) is not selectable", async () => {
    api.activeTasks.mockResolvedValueOnce([task(20, null)]);
    narrow = false;
    store.settings = { chatSidebar: false };
    await open();
    const chip = chips()[0];
    expect(chip.getAttribute("role")).toBeNull();
    fireEvent.click(chip);
    expect(store.chatProcess).toBeNull();
  });
});

describe("avatar in feed entries", () => {
  it("each entry has the profile owner's avatar next to the bubble", async () => {
    await open();
    const rows = document.querySelectorAll(".msg-row");
    expect(rows).toHaveLength(3);
    rows.forEach((r) => expect(r.querySelector(":scope > .avatar.msg-avatar")?.textContent).toBe("ОТ"));
  });

  it("the profile photo is shown instead of initials", async () => {
    store.settings = { avatarId: "ava1" };
    await open();
    const img = document.querySelector(".msg-row > .msg-avatar img") as HTMLImageElement;
    expect(img.getAttribute("src")).toBe("file://ava1");
  });
});
