import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { useState } from "react";
import { DateInput, hasInvalidField, Modal, TimeInput } from "./ui";

describe("themed date field", () => {
  it("shows 04.12.2026, and typed 5.12.2026 becomes 2026-12-05 on blur", () => {
    const on = vi.fn();
    render(<DateInput value="2026-12-04" onChange={on} label="Дата" />);
    const f = screen.getByRole("textbox", { name: "Дата" }) as HTMLInputElement;
    expect(f.value).toBe("04.12.2026");
    fireEvent.change(f, { target: { value: "5.12.2026" } });
    fireEvent.blur(f);
    expect(on).toHaveBeenCalledWith("2026-12-05");
  });
  it("marks an invalid date and does not emit it", () => {
    const on = vi.fn();
    render(<DateInput value="2026-12-04" onChange={on} label="Дата" />);
    const f = screen.getByRole("textbox", { name: "Дата" });
    fireEvent.change(f, { target: { value: "31.02.2026" } });
    fireEvent.blur(f);
    expect(on).not.toHaveBeenCalled();
    expect(f.getAttribute("aria-invalid")).toBe("true");
  });
  it("rejects a date earlier than min", () => {
    const on = vi.fn();
    render(<DateInput value="2026-12-04" min="2026-12-04" onChange={on} label="Дата" />);
    const f = screen.getByRole("textbox", { name: "Дата" });
    fireEvent.change(f, { target: { value: "01.12.2026" } });
    fireEvent.blur(f);
    expect(on).not.toHaveBeenCalled();
  });
  it("calendar button opens the month and clicking a day selects it", () => {
    const on = vi.fn();
    render(<DateInput value="2026-12-04" onChange={on} label="Дата" />);
    fireEvent.click(screen.getByRole("button", { name: "Обрати в календарі" }));
    fireEvent.click(screen.getByRole("button", { name: "10.12.2026" }));
    expect(on).toHaveBeenCalledWith("2026-12-10");
  });
});

describe("themed time field", () => {
  it("930 becomes 09:30 on blur; ▲ adds a quarter hour", () => {
    const on = vi.fn();
    render(<TimeInput value="17:00" onChange={on} label="Час" />);
    const f = screen.getByRole("textbox", { name: "Час" }) as HTMLInputElement;
    expect(f.value).toBe("17:00");
    fireEvent.change(f, { target: { value: "930" } });
    fireEvent.blur(f);
    expect(on).toHaveBeenCalledWith("09:30");
    fireEvent.click(screen.getByRole("button", { name: "Більше" }));
    expect(on).toHaveBeenLastCalledWith("17:15");
  });
});

describe("optional date field", () => {
  it("a cleared field emits an empty value meaning 'no end'", () => {
    const on = vi.fn();
    render(<DateInput optional value="2026-12-31" onChange={on} label="До" />);
    const f = screen.getByRole("textbox", { name: "До" });
    fireEvent.change(f, { target: { value: "" } });
    fireEvent.blur(f);
    expect(on).toHaveBeenCalledWith("");
  });
});

describe("date and time fields inside a dialog", () => {
  it("Esc in the calendar closes only the calendar, not the whole dialog", () => {
    const close = vi.fn();
    render(
      <Modal title="Подія" onClose={close}>
        <DateInput value="2026-12-04" onChange={vi.fn()} label="Дата" />
      </Modal>,
    );
    fireEvent.click(screen.getByRole("button", { name: "Обрати в календарі" }));
    expect(document.querySelector(".date-pop")).not.toBeNull();
    fireEvent.keyDown(document.activeElement ?? document.body, { key: "Escape" });
    expect(document.querySelector(".date-pop")).toBeNull();
    expect(close).not.toHaveBeenCalled();
  });
  it("the calendar renders above the dialog (in <body>), not inside it where scrolling clipped it", () => {
    render(
      <Modal title="Подія" onClose={vi.fn()}>
        <DateInput value="2026-12-04" onChange={vi.fn()} label="Дата" />
      </Modal>,
    );
    fireEvent.click(screen.getByRole("button", { name: "Обрати в календарі" }));
    const pop = document.querySelector(".date-pop")!;
    expect(pop.closest(".modal")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "10.12.2026" }));
    expect(document.querySelector(".date-pop")).toBeNull();
  });
  it("Enter in the date field accepts the input and submits the form like a native field", async () => {
    const submit = vi.fn((e: Event) => e.preventDefault());
    const Form = () => {
      const [v, setV] = useState("2026-12-04");
      return (
        <form onSubmit={(e) => submit(e.nativeEvent)} data-v={v}>
          <DateInput value={v} onChange={setV} label="Дата" />
        </form>
      );
    };
    const { container } = render(<Form />);
    const f = screen.getByRole("textbox", { name: "Дата" });
    fireEvent.change(f, { target: { value: "5.12.2026" } });
    fireEvent.keyDown(f, { key: "Enter" });
    await new Promise((r) => setTimeout(r, 10));
    expect(container.querySelector("form")?.dataset.v).toBe("2026-12-05");
    expect(submit).toHaveBeenCalledTimes(1);
  });
  it("an invalid value blocks submit and returns focus to the field", () => {
    const { container } = render(
      <form>
        <DateInput value="2026-12-04" onChange={vi.fn()} label="Дата" />
      </form>,
    );
    const f = screen.getByRole("textbox", { name: "Дата" });
    expect(hasInvalidField(container)).toBe(false);
    fireEvent.change(f, { target: { value: "31.02.2026" } });
    fireEvent.blur(f);
    expect(hasInvalidField(container)).toBe(true);
    expect(document.activeElement).toBe(f);
  });
  it("typed '9' with value 09:00 displays as 09:00", () => {
    render(<TimeInput value="09:00" onChange={vi.fn()} label="Час" />);
    const f = screen.getByRole("textbox", { name: "Час" }) as HTMLInputElement;
    fireEvent.change(f, { target: { value: "9" } });
    fireEvent.blur(f);
    expect(f.value).toBe("09:00");
  });
  it("picking the same day in the calendar clears invalid input", () => {
    render(<DateInput value="2026-12-04" onChange={vi.fn()} label="Дата" />);
    const f = screen.getByRole("textbox", { name: "Дата" }) as HTMLInputElement;
    fireEvent.change(f, { target: { value: "abc" } });
    fireEvent.blur(f);
    fireEvent.click(screen.getByRole("button", { name: "Обрати в календарі" }));
    fireEvent.click(screen.getByRole("button", { name: "04.12.2026" }));
    expect(f.value).toBe("04.12.2026");
    expect(f.getAttribute("aria-invalid")).toBeNull();
  });
});
