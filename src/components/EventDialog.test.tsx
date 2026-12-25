import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { PlannerEvent } from "../api";

const app = { bump: vi.fn(), fail: vi.fn() };
vi.mock("../state/app", () => ({ useApp: () => app }));
const series: PlannerEvent = {
  id: 7,
  title: "Стендап",
  startAt: new Date(2026, 11, 7, 10, 0).getTime(),
  status: "planned",
  kind: "event",
  seriesId: 3,
  repeat: "daily",
  repeatUntil: null,
  reminders: [],
  comments: [],
} as unknown as PlannerEvent;
const api = {
  event: vi.fn(async () => series),
  createEvent: vi.fn(async () => series),
  updateEvent: vi.fn(async () => series),
  deleteEvent: vi.fn(async () => {}),
  setEventStatus: vi.fn(async () => series),
};
vi.mock("../api", () => ({ api }));
vi.mock("./EventTimer", () => ({ EventTimer: () => null }));

const { EventDialog } = await import("./EventDialog");

beforeEach(() => vi.clearAllMocks());

describe("event dialog", () => {
  it("saving while an existing event is loading does not create a copy", async () => {
    let done!: (e: PlannerEvent) => void;
    api.event.mockImplementationOnce(() => new Promise((r) => (done = r)));
    render(<EventDialog eventId={7} initialDay="2026-12-07" onClose={vi.fn()} />);
    fireEvent.change(screen.getByRole("textbox", { name: "Назва" }), { target: { value: "Стендап 2" } });
    fireEvent.submit(document.getElementById("event-form")!);
    expect(api.createEvent).not.toHaveBeenCalled();
    done(series);
    await screen.findByDisplayValue("Стендап");
  });

  it("an empty title on Schedule shows an explanation under the field instead of nothing", () => {
    render(<EventDialog initialDay="2026-12-07" onClose={vi.fn()} />);
    fireEvent.click(screen.getByRole("button", { name: "Запланувати" }));
    expect(screen.getByRole("alert").textContent).toMatch(/назв/i);
    expect(api.createEvent).not.toHaveBeenCalled();
  });

  it("'Until date' before the event date shows an explanation and the event is not saved", () => {
    render(<EventDialog initialDay="2026-12-07" initialTime="10:00" initialTitle="Біг" onClose={vi.fn()} />);
    fireEvent.change(screen.getByDisplayValue("Не повторювати"), { target: { value: "daily" } });
    const until = screen.getByRole("textbox", { name: "До дати" });
    fireEvent.change(until, { target: { value: "01.12.2026" } });
    fireEvent.blur(until);
    expect(screen.getByRole("alert").textContent).toMatch(/раніше/);
    fireEvent.click(screen.getByRole("button", { name: "Запланувати" }));
    expect(api.createEvent).not.toHaveBeenCalled();
  });

  it("deleting a recurring event asks 'What to delete?' rather than 'What to change?'", async () => {
    render(<EventDialog eventId={7} initialDay="2026-12-07" onClose={vi.fn()} />);
    await waitFor(() => expect(screen.getByDisplayValue("Стендап")).toBeTruthy());
    fireEvent.click(screen.getByRole("button", { name: /Видалити/ }));
    expect(screen.getByText(/Що видалити\?/)).toBeTruthy();
    expect(screen.queryByText(/Що змінити\?/)).toBeNull();
  });

  it("choosing the status an event already has does nothing: it is not finished twice", async () => {
    api.event.mockResolvedValueOnce({ ...series, status: "done" });
    render(<EventDialog eventId={7} initialDay="2026-12-07" onClose={vi.fn()} />);
    await screen.findByDisplayValue("Стендап");
    const option = (name: string) => screen.getByText(name).closest("button")!;
    fireEvent.click(option("Виконано"));
    expect(api.setEventStatus).not.toHaveBeenCalled();
    fireEvent.click(option("Заплановано"));
    expect(api.setEventStatus).toHaveBeenCalledWith(7, "planned");
  });
});
