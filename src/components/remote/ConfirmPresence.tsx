import type { RemoteComputer } from "../../api/remote";
export function ConfirmPresence({ onDone }: { computer: RemoteComputer; onDone: () => void }) {
  return <button onClick={onDone}>…</button>;
}
