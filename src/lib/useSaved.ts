import { useCallback, useEffect, useRef, useState } from "react";

/** A choice stored in profile settings, which arrive after the page first renders (sign-in, restart
 *  after an update): until the user picks something, the value is taken over when it arrives.
 *  Returns [value, setValue, chosenByUser]. */
export function useSaved<T>(saved: T | null): [T | null, (v: T | null) => void, () => void] {
  const [value, setValue] = useState<T | null>(saved);
  const chosen = useRef(false);
  useEffect(() => {
    if (!chosen.current && saved != null) setValue(saved);
  }, [saved]);
  const pick = useCallback(() => {
    chosen.current = true;
  }, []);
  return [value, setValue, pick];
}
