import { useEffect, useState } from "react";

/**
 * Whole seconds until `ends_ms`, or until `duration_s` after `key` has appeared; 0 when they are
 * over. `null`: it does not end by itself.
 */
export function useLeft(key: unknown, duration_s: number, ends_ms: number | null = null): number | null {
  const [shown, setShown] = useState(() => ({ key, at: Date.now() }));
  const [now, setNow] = useState(shown.at);
  if (shown.key !== key) {
    const at = Date.now();
    setShown({ key, at });
    setNow(at);
  }
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 250);
    return () => clearInterval(timer);
  }, []);
  if (ends_ms === null && duration_s <= 0) return null;
  const end = ends_ms ?? shown.at + duration_s * 1000;
  return Math.max(0, Math.ceil((end - now) / 1000));
}
