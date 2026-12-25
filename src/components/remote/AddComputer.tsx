import type { RemoteComputer } from "../../api/remote";
export function AddComputer({ onCancel }: { onDone: (c: RemoteComputer) => void; onCancel: () => void }) {
  return <button onClick={onCancel}>…</button>;
}
