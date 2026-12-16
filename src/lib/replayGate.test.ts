import { Terminal } from "@xterm/xterm";
import { describe, expect, it } from "vitest";
import { replayGate } from "./replayGate";

// As in FlowTerminal: everything the terminal wants to send goes through the gate.
function setup() {
  const t = new Terminal({ allowProposedApi: false });
  const gate = replayGate();
  const sent: string[] = [];
  t.onData((d) => {
    if (gate.canSend()) sent.push(d);
  });
  const receive = (data: string) =>
    new Promise<void>((done) => {
      const replay = gate.begin();
      t.write(data, () => {
        if (replay) gate.end();
        done();
      });
    });
  return { sent, receive };
}

describe("saved channel screen", () => {
  it("old terminal queries in it do not produce replies to the program", async () => {
    const { sent, receive } = setup();
    // tmux and agents query the terminal about itself (DA1, DA2); these remain in the saved screen.
    await receive("привіт\x1b[c\x1b[>c");
    expect(sent).toEqual([]);
  });

  it("live queries after the saved screen get a reply", async () => {
    const { sent, receive } = setup();
    await receive("");
    await receive("\x1b[c");
    expect(sent.join("")).toBe("\x1b[?1;2c");
  });
});
