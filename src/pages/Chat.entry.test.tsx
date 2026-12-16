// A chat entry started from the planner: the calendar icon opens the event itself.
import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { Message, Task } from "../api";

const app = { fail: vi.fn(), setOpenEventId: vi.fn(), toast: vi.fn(), bump: vi.fn() };
vi.mock("../state/app", () => ({ useApp: () => app }));
vi.mock("../api", () => ({ api: {}, fileUrl: (id: string) => id }));
vi.mock("../layout/Shell", () => ({ TopBar: () => null }));

const { MessageItem } = await import("./Chat");

const task = (over: Partial<Task> = {}): Task =>
  ({
    id: 3,
    messageId: 1,
    title: "Нарада",
    day: "2026-12-07",
    state: "paused",
    createdAt: 0,
    doneAt: null,
    intervals: [{ start: 0, end: 60_000 }],
    ...over,
  }) as Task;
const msg = (t: Task | null): Message =>
  ({
    id: 1,
    day: "2026-12-07",
    createdAt: 0,
    kind: "text",
    body: "Нарада",
    mark: "",
    eventId: null,
    attachments: [],
    task: t,
    steps: [],
    reportOpen: null,
  }) as unknown as Message;
const item = (m: Message) => (
  <MessageItem m={m} selected={false} selStep={null} onSelect={vi.fn()} onPick={vi.fn()} onChanged={vi.fn()} />
);

describe("entry started from the planner", () => {
  it("the calendar icon opens its event", () => {
    render(item(msg(task({ eventId: 7 }))));
    fireEvent.click(screen.getByRole("button", { name: "Подія з планера — відкрити" }));
    expect(app.setOpenEventId).toHaveBeenCalledWith(7);
  });

  it("a regular timer entry has no such icon", () => {
    render(item(msg(task({ eventId: null }))));
    expect(screen.queryByRole("button", { name: "Подія з планера — відкрити" })).toBeNull();
  });
});
