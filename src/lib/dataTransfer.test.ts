import { describe, expect, it } from "vitest";
import type { ImportCandidate } from "../api";
import { backupFileName, defaultTake, initialChoices } from "./dataTransfer";

const c = (id: string, importedChange: number, localChange: number | null): ImportCandidate => ({
  id,
  login: id,
  name: id,
  color: "#000",
  importedChange,
  localChange,
});

describe("defaultTake", () => {
  it("takes a new profile", () => expect(defaultTake(c("a", 1, null))).toBe(true));
  it("takes an existing one only if the copy is newer", () => {
    expect(defaultTake(c("a", 200, 100))).toBe(true);
    expect(defaultTake(c("a", 100, 200))).toBe(false);
    expect(defaultTake(c("a", 100, 100))).toBe(false);
  });
});

describe("initialChoices", () => {
  it("builds a selection for all profiles", () => {
    expect(initialChoices([c("a", 1, null), c("b", 1, 5)])).toEqual({ a: true, b: false });
  });
});

describe("backupFileName", () => {
  it("includes the date and extension", () =>
    expect(backupFileName("2026-12-01")).toBe("Workflowice-2026-12-01.wfbackup"));
});
