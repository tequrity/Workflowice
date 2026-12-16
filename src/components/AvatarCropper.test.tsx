import { act, fireEvent, render, screen } from "@testing-library/react";
import { useEffect } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

// The library provides the frame and gestures (jsdom does not load images), so the stub reports the selected area immediately.
const area = { x: 10, y: 20, width: 300, height: 300 };
function FakeCropper({
  onCropComplete,
  cropperProps,
  zoom,
  mediaProps,
}: {
  onCropComplete: (a: unknown, b: unknown) => void;
  cropperProps: Record<string, string>;
  zoom: number;
  mediaProps: { onError: () => void };
}) {
  useEffect(() => {
    onCropComplete(area, area);
  }, [onCropComplete]);
  return (
    <div tabIndex={0} data-zoom={zoom} {...cropperProps}>
      <img alt="" data-testid="media" onError={mediaProps.onError} />
    </div>
  );
}
vi.mock("react-easy-crop", () => ({ default: FakeCropper }));
const cropAvatar = vi.fn(async () => ({ bytes: new Uint8Array([1, 2, 3]), mime: "image/jpeg" }));
vi.mock("../lib/avatarCrop", async (orig) => ({
  ...(await orig<typeof import("../lib/avatarCrop")>()),
  cropAvatar: (...a: unknown[]) => cropAvatar(...(a as [])),
}));

const { AvatarCropper } = await import("./AvatarCropper");

beforeEach(() => {
  URL.createObjectURL = vi.fn(() => "blob:demo");
  URL.revokeObjectURL = vi.fn();
  cropAvatar.mockClear();
});
afterEach(() => vi.useRealTimers());

const file = new Blob(["x"], { type: "image/jpeg" });
const slider = () => screen.getByRole("slider", { name: "Масштаб" }) as HTMLInputElement;

describe("profile photo crop dialog", () => {
  it("round area with a zoom slider, Cancel and Save", () => {
    render(<AvatarCropper file={file} onCancel={vi.fn()} onSave={vi.fn()} />);
    expect(screen.getByRole("dialog")).toBeTruthy();
    expect(screen.getByRole("img", { name: /Частина фото/ })).toBeTruthy();
    expect(slider().value).toBe("1");
    expect(screen.getByRole("button", { name: "Скасувати" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Зберегти" })).toBeTruthy();
  });

  it("+ zooms in, − zooms out; zoom stays within 1 to 4", () => {
    render(<AvatarCropper file={file} onCancel={vi.fn()} onSave={vi.fn()} />);
    const box = screen.getByRole("img", { name: /Частина фото/ });
    fireEvent.keyDown(box, { key: "+" });
    fireEvent.keyDown(box, { key: "+" });
    expect(Number(slider().value)).toBeCloseTo(1.2);
    fireEvent.keyDown(box, { key: "-" });
    expect(Number(slider().value)).toBeCloseTo(1.1);
    for (let i = 0; i < 5; i++) fireEvent.keyDown(box, { key: "-" });
    expect(slider().value).toBe("1");
    expect((screen.getByRole("button", { name: "Зменшити" }) as HTMLButtonElement).disabled).toBe(true);
    for (let i = 0; i < 40; i++) fireEvent.click(screen.getByRole("button", { name: "Збільшити" }));
    expect(slider().value).toBe("4");
  });

  it("the slider changes the zoom", () => {
    render(<AvatarCropper file={file} onCancel={vi.fn()} onSave={vi.fn()} />);
    fireEvent.change(slider(), { target: { value: "2.5" } });
    expect(slider().value).toBe("2.5");
  });

  it("Save crops the selected area and returns a square", async () => {
    const onSave = vi.fn();
    render(<AvatarCropper file={file} onCancel={vi.fn()} onSave={onSave} />);
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Зберегти" }));
    });
    expect(cropAvatar).toHaveBeenCalledWith(file, area);
    expect(onSave).toHaveBeenCalledWith({ bytes: new Uint8Array([1, 2, 3]), mime: "image/jpeg" });
  });

  it("Cancel and Esc save nothing", () => {
    const onCancel = vi.fn();
    const onSave = vi.fn();
    render(<AvatarCropper file={file} onCancel={onCancel} onSave={onSave} />);
    fireEvent.click(screen.getByRole("button", { name: "Скасувати" }));
    fireEvent.keyDown(window, { key: "Escape" });
    expect(onCancel).toHaveBeenCalledTimes(2);
    expect(onSave).not.toHaveBeenCalled();
    expect(cropAvatar).not.toHaveBeenCalled();
  });

  it("a photo that cannot be opened (e.g. HEIC) shows a clear message and Save is disabled", () => {
    render(<AvatarCropper file={file} onCancel={vi.fn()} onSave={vi.fn()} />);
    fireEvent.error(screen.getByTestId("media"));
    expect(screen.getByRole("alert").textContent).toMatch(/Не вдалося відкрити/);
    expect((screen.getByRole("button", { name: "Зберегти" }) as HTMLButtonElement).disabled).toBe(true);
  });
});
