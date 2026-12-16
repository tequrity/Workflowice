// Filters the terminal's replies to a replayed screen. When a channel is opened, the terminal receives the screen the
// program printed earlier, together with its queries to the terminal at that time ("who are you?" (DA1/DA2), "where is
// the cursor?"…). The terminal answers them again, and without this filter the answer would reach the program as typed
// text, e.g. `?1;2c>0;276;0c`. So answers produced while the saved screen is being drawn are not sent. The first
// message after connecting is always the saved screen (the core sends it even when empty).
export type ReplayGate = {
  /** A new message from the core; `true` means it is the saved screen. */
  begin(): boolean;
  /** The saved screen has been drawn. */
  end(): void;
  /** Whether input may be sent to the program. */
  canSend(): boolean;
};

export function replayGate(): ReplayGate {
  let first = true;
  let replaying = false;
  return {
    begin() {
      if (!first) return false;
      first = false;
      replaying = true;
      return true;
    },
    end() {
      replaying = false;
    },
    canSend: () => !replaying,
  };
}
