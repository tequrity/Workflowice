import type { ReminderPayload } from "../api";
import type { LongTaskPayload } from "../api";
import { reminderRole, reminderWhen } from "./ReminderWindow";

const payload = (kind: string, startAt: number): ReminderPayload => ({
  reminder: { reminderId: 1, eventId: 1, title: "Дзвінок", kind, startAt, offsetMin: 15 },
  day: "2026-01-01",
  sound: "none",
  volume: 0,
  lang: "uk",
  appearance: {},
});

describe("reminderWhen — reminder caption", () => {
  it('a countdown is always "time is up"', () => expect(reminderWhen(payload("countdown", 0), 1000)).toBe("countdown"));
  it('an event within a minute is "now"', () => expect(reminderWhen(payload("planned", 30_000), 0)).toBe("now"));
  it("a later event shows the time remaining", () =>
    expect(reminderWhen(payload("planned", 15 * 60_000), 0)).toBe(15 * 60_000));
});

describe("reminderRole — which theme sound to play", () => {
  it("countdown end is a notification", () => expect(reminderRole(payload("countdown", 0))).toBe("notify"));
  it("a planner event is a reminder", () => expect(reminderRole(payload("planned", 0))).toBe("reminder"));
  it("a long-running task is a reminder", () =>
    expect(
      reminderRole({
        long: {},
        day: "2026-01-01",
        sound: "theme",
        volume: 1,
        lang: "uk",
        appearance: {},
      } as unknown as LongTaskPayload),
    ).toBe("reminder"));
});
