// A sentence at the bottom of the window that goes away after a moment.

import "./toast.css";
import { Named } from "../Named.tsx";
import { useEffect, useState } from "../react.ts";

/** So long it stays, in milliseconds. */
const READ = 6000;

export function useToast(): [string | null, (said: string | null) => void] {
  const [said, say] = useState<{ text: string } | null>(null);
  useEffect(() => {
    if (said === null) return;
    const timer = setTimeout(() => say(null), READ);
    return () => clearTimeout(timer);
  }, [said]);
  // The same sentence once more is a new one.
  return [said?.text ?? null, (text) => say(text === null ? null : { text })];
}

export const Toast = ({ said }: { said: string | null }) => (
  <p className="part-toast" role="status" data-empty={said === null || undefined}>{said !== null && <Named text={said} />}</p>
);
