import { fireEvent, render, screen } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import type { DataInfo, ImportCandidate } from "../api";

const info = { dir: "/demo", portable: false, changeable: true } as DataInfo;
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: async () => "/demo/copy.wfbackup", save: vi.fn() }));
vi.mock("../state/app", () => ({ useApp: () => ({ fail: vi.fn(), toast: vi.fn() }) }));
vi.mock("../api", () => ({
  api: { dataInfo: async () => info, dataImportInspect: async (): Promise<ImportCandidate[]> => [] },
}));

const { DataFolder } = await import("./DataFolder");

it("the import dialog says that access to Flow has to be allowed again", async () => {
  render(<DataFolder />);
  fireEvent.click(await screen.findByRole("button", { name: "Імпортувати з файлу…" }));
  expect(await screen.findByText(/Дозволи на віддалений доступ до Flow не відновлюються/)).toBeTruthy();
});
