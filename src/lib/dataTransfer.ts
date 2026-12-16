// Import and export of the data folder: what to suggest by default.
import type { ImportCandidate } from "../api";

/** Take a profile from the backup? New ones yes; existing ones only if the backup copy is newer (the user decides). */
export function defaultTake(c: ImportCandidate): boolean {
  return c.localChange === null || c.importedChange > c.localChange;
}

/** Initial selection for the import dialog: id → take from backup. */
export function initialChoices(list: ImportCandidate[]): Record<string, boolean> {
  return Object.fromEntries(list.map((c) => [c.id, defaultTake(c)]));
}

/** Default export file name: Workflowice-2026-12-01.wfbackup. */
export function backupFileName(day: string): string {
  return `Workflowice-${day}.wfbackup`;
}
