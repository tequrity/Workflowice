// The made-up computers of ?remote=…: laptop (online), studio (online, view only), home (offline).
//   ?remote=1        everything works; ?remote=broken — the laptop's connection is lost; ?remote=confirm — it asks for
//                    confirmation; ?remote=many — several options can be ticked; ?remote=unclear — the question's options aren't recognised; ?remote=empty — none added.
// The pages are opened by clicks (e2e/screenshots.mjs) or by the saved choice: ?rch=shop|api|docs|sh.
import type { FeedItem } from "../src/api";
import type { RemoteChannel, RemoteNews } from "../src/api/remote";

type Args = Record<string, unknown>;
const HOUR = 3_600_000;

const ch = (uid: string, name: string, agent: string | null, p: Partial<RemoteChannel> = {}): RemoteChannel => ({
  uid,
  name,
  agent,
  ownCommand: false,
  folder: name,
  running: true,
  unread: false,
  waiting: false,
  exit: null,
  ...p,
});
const person = (text: string): FeedItem => ({ kind: "person", text, at: null, images: [] });
const agent = (text: string): FeedItem => ({ kind: "agent", text, at: null });
const act = (tool: "read" | "edit" | "search", name: string, detail: string, diff: string | null = null): FeedItem => ({
  kind: "action",
  id: `${name}${detail}`,
  tool: tool as never,
  name,
  detail,
  output: diff ? null : "ok",
  diff,
  failed: false,
  at: null,
});

export function demoRemote(mode: string | null, uk: boolean) {
  /** ?rlag=ms: how long the way to the computer and back takes. */
  const lag = Number(new URLSearchParams(location.search).get("rlag") ?? 20);
  /** The sizes the page asked for, for the layout check. */
  const asked: string[] = [];
  Object.assign(window, { remoteSizes: asked });
  let terminal: { onmessage: (m: number[]) => void } | undefined;
  const say = (a: string, b: string) => (uk ? a : b);
  const now = Date.now();
  const computers =
    !mode || mode === "empty"
      ? []
      : [
          { id: "laptop", name: say("Ноутбук", "Laptop"), level: "control", added: now - 90 * HOUR, lastSeen: now },
          { id: "studio", name: say("Студія", "Studio"), level: "view", added: now - 90 * HOUR, lastSeen: now },
          {
            id: "home",
            name: say("Домашній ПК", "Home PC"),
            level: "control",
            added: now - 90 * HOUR,
            lastSeen: now - 15 * HOUR,
          },
        ];
  const channels: Record<string, RemoteChannel[]> = {
    laptop: [
      ch("api", "demo-api", "codex"),
      ch("shop", "demo-shop", "claude", { waiting: true, unread: true }),
      ch("docs", "demo-docs", "claude", { running: false }),
      ch("sh", say("Термінал", "Terminal"), null),
    ],
    studio: [ch("video", "demo-video", "claude"), ch("tests", "demo-tests", "codex", { unread: true })],
  };
  const emit = (n: RemoteNews) =>
    void import("@tauri-apps/api/event").then(({ emit }) => emit("remote-event", n).catch(() => {}));
  const menu =
    mode === "unclear"
      ? ["Update 3 packages?", "› patch only", "  patch and minor", "  cancel"]
      : mode === "many"
        ? [
            "Which parts to test?",
            "",
            "❯ 1. [✔] Discounts",
            "         the new rule and its limits",
            "  2. [ ] Orders",
            "  3. [✔] Payments",
            "  4. [ ] Type something else",
            "     Submit",
            "space to toggle · esc to cancel",
          ]
        : [
            "Bash command",
            "",
            "  npm test -- discount",
            "",
            "Do you want to proceed?",
            "❯ 1. Yes",
            "  2. Yes, and don't ask again for npm test",
            "  3. No, and tell the agent what to do differently",
          ];
  let hash = 1;
  const screenOf = (c: RemoteChannel) => ({
    cols: 120,
    rows: 32,
    cursor: null,
    lines: c.waiting
      ? menu
      : c.agent
        ? [
            say("● Оплата вже окремо, переношу замовлення", "● Payments are done, moving the orders"),
            "  ☒ src/payments.ts",
            "  ☐ src/orders.ts",
            "✻ Working… (1m 12s · esc to interrupt)",
            "─".repeat(60),
            "❯ ",
            "─".repeat(60),
          ]
        : ["$ "],
    hash: `h${hash}`,
    asks: c.waiting,
  });
  const patch = [
    "diff --git a/src/discount.ts b/src/discount.ts",
    "--- a/src/discount.ts",
    "+++ b/src/discount.ts",
    "@@ -4,2 +4,3 @@",
    "-return total;",
    "+const k = loyal ? 0.9 : 1;",
    "+return total * k;",
    "",
  ].join("\n");
  const part = (text: string) => ({ part: { text, next: null, hash: "x" } });
  const tree: Record<string, [string, boolean][]> = {
    "": [
      ["demo-api", true],
      ["demo-docs", true],
      ["demo-shop", true],
    ],
    "demo-shop": [
      ["src", true],
      ["tests", true],
      ["README.md", false],
      ["package.json", false],
    ],
    "demo-shop/src": [
      ["cart.ts", false],
      ["discount.ts", false],
    ],
  };
  const op = (computer: string, name: string, a: Args): unknown => {
    const list = channels[computer] ?? [];
    const c = list.find((x) => x.uid === a.channel) ?? list[0];
    switch (name) {
      case "channels":
        return { channels: { channels: structuredClone(list) } };
      case "agents":
        return {
          agents: {
            agents: [
              { id: "claude", name: "Claude Code", compacts: true },
              { id: "codex", name: "Codex", compacts: true },
              { id: "local", name: "", compacts: false },
            ],
          },
        };
      case "feed": {
        const items =
          c.uid === "shop"
            ? [
                person(
                  say(
                    "Додай знижку 10% для постійних покупців і онови тести.",
                    "Add a 10% loyalty discount and update the tests.",
                  ),
                ),
                act("read", "Read", "src/cart.ts"),
                act(
                  "edit",
                  "Edit",
                  "src/discount.ts",
                  "@@ -4,2 +4,3 @@\n-return total;\n+const k = loyal ? 0.9 : 1;\n+return total * k;",
                ),
                agent(
                  say(
                    "Знижку додано. Щоб перевірити, хочу запустити тести.",
                    "The discount is in. To check it, I'd like to run the tests.",
                  ),
                ),
              ]
            : [
                person(
                  say("Розділи маршрути замовлень і оплати на два файли.", "Split order and payment routes in two."),
                ),
                act("search", "Grep", "router.post"),
                act("read", "Read", "src/routes.ts"),
                agent(
                  say(
                    "Маршрутів сім: чотири про замовлення, три про оплату. Почну з оплати, вона ні від чого не залежить.",
                    "Seven routes: four for orders, three for payment. I'll start with payment, nothing depends on it.",
                  ),
                ),
              ];
        return { feed: { supported: true, session: "s1", stamp: "1", total: items.length, start: 0, items } };
      }
      case "screen":
        return { screen: screenOf(c) };
      case "files":
        return {
          files: {
            cut: false,
            entries: (tree[a.path as string] ?? []).map(([n, dir]) => ({
              name: n,
              dir,
              path: a.path ? `${a.path}/${n}` : n,
            })),
          },
        };
      case "readFile":
        return { text: part((a.path as string).endsWith(".md") ? "# demo-shop\n\n- npm test\n" : "export {};\n") };
      case "git":
        return {
          git: {
            local: { branch: "main", head: "a1b2c3d", changed: 3, untracked: 0, tags: [] },
            remotes: [
              {
                name: "origin",
                url: "",
                reachable: true,
                missingBranch: false,
                ahead: 0,
                behind: 0,
                newerUnknown: false,
                missingTags: [],
              },
            ],
          },
        };
      case "diff":
        return {
          diff: {
            base: null,
            commits: 0,
            truncated: false,
            files: [{ path: "src/discount.ts", added: 2, removed: 1, untracked: false }],
            patch: part(patch).part,
          },
        };
      case "sessions":
        return {
          sessions: {
            supported: true,
            contextTokens: null,
            sessions: [
              {
                id: "s1",
                title: say("Знижка постійним", "Loyalty discount"),
                started: now,
                updated: now - HOUR,
                bytes: 48_000,
              },
            ],
          },
        };
      case "usage":
        return { usage: { rows: [] } };
      case "search":
        return { hits: { hits: [] } };
      case "pressKey":
        hash++;
        c.waiting = false;
        emit({ type: "event", computer, event: { kind: "channels" } });
        return { done: {} };
      case "start":
      case "stop":
        c.running = name === "start";
        c.waiting = false;
        emit({ type: "event", computer, event: { kind: "channels" } });
        return { done: {} };
      case "renameChannel":
        c.name = a.name as string;
        return { channel: { channel: c } };
      default:
        return { done: {} };
    }
  };
  /** The agent draws its screen for the width it has, like a real one. */
  const drawn = (cols: number, rows: number) => {
    const inside = Math.min(100, cols - 2);
    return [
      `~/${say("Проєкти", "Projects")}/demo-shop  (main)  ${cols}×${rows}`,
      "",
      say(
        "› Додай знижку 10% для постійних покупців і онови тести.",
        "› Add a 10% loyalty discount and update the tests.",
      ),
      "",
      "● Read src/cart.ts (84 lines)",
      "● Update src/discount.ts",
      "  ⎿ 4 - return total;",
      "    4 + const k = loyal ? 0.9 : 1;",
      "    5 + return total * k;",
      "",
      `╭${"─".repeat(inside)}╮`,
      ...menu.map((l) => `│ ${l.slice(0, inside - 2).padEnd(inside - 2)} │`),
      `╰${"─".repeat(inside)}╯`,
    ].join("\r\n");
  };
  return {
    remote_computers: () => computers,
    remote_watch: (a: Args) => {
      const id = a.computer as string;
      const news = (state: "online" | "waiting" | "confirm") => emit({ type: "state", computer: id, state });
      setTimeout(() => {
        if (id === "home") return news("waiting");
        if (id === "laptop" && mode === "confirm") return news("confirm");
        news("online");
        if (id === "laptop" && mode === "broken") setTimeout(() => news("waiting"), 700);
      }, 30);
    },
    remote_probe: () => ({ ms: 4, level: "control", confirm: false }),
    remote_wake: () => undefined,
    remote_presence_state: () => ({ problem: null, code: true }),
    remote_presence: () => "cancelled",
    remote_pair_start: () => ({ name: say("Ноутбук", "Laptop"), words: ["orbit", "velvet", "canyon", "maple"] }),
    remote_pair_confirm: () => new Promise(() => {}),
    remote_pair_cancel: () => undefined,
    remote_call: (a: Args) => {
      const [[name, args]] = Object.entries(a.op as Record<string, Args>);
      return op(a.computer as string, name, args);
    },
    remote_attach: (a: Args) => {
      const sink = a.sink as { onmessage: (m: number[]) => void };
      terminal = sink;
      const body = [...new TextEncoder().encode(drawn(120, 32))];
      const head = new Uint8Array(21);
      const v = new DataView(head.buffer);
      v.setBigUint64(9, BigInt(body.length), true);
      v.setUint16(17, 120, true);
      v.setUint16(19, 32, true);
      // Kind, then the header of `readAttach` (src/lib/flow.ts), then the screen.
      setTimeout(() => sink.onmessage([0, ...head, ...body]), 20);
      return 1;
    },
    remote_drawn: () => undefined,
    remote_input: () => undefined,
    // As the computer does: whoever asks last gets the size.
    remote_resize: (a: Args) => {
      const [cols, rows] = [a.cols as number, a.rows as number];
      asked.push(`${cols}x${rows}`);
      const again = new TextEncoder().encode(`\x1b[2J\x1b[3J\x1b[H${drawn(cols, rows)}`);
      setTimeout(() => {
        terminal?.onmessage([2, cols & 255, cols >> 8, rows & 255, rows >> 8]);
        terminal?.onmessage([1, ...again]);
      }, lag);
    },
    remote_detach: () => undefined,
    remote_upload: () => "file.png",
  };
}
