// Which cards show their settings. The board remembers it on this computer and not in the
// project, and the page is the only one that has to know.

import { useMemo, useRef, useState } from "../react.ts";
import type { Server } from "../server.ts";

export type Opened = {
  names: ReadonlySet<string>;
  /** Opens a card, or folds it again. */
  turn: (name: string) => void;
  /** A step got another name, and its card stays as it was. */
  rename: (from: string, to: string) => void;
};

export function useOpened(first: readonly string[], server: Server): Opened {
  const [names, setNames] = useState<ReadonlySet<string>>(() => new Set(first));
  const latest = useRef(names);
  /** One after the other, so that the last click counts. */
  const sent = useRef<Promise<unknown>>(Promise.resolve());
  return useMemo(() => {
    const put = (change: (names: Set<string>) => void) => {
      const next = new Set(latest.current);
      change(next);
      latest.current = next;
      setNames(next);
      // If that fails, a card is folded the next time, and nothing is lost.
      sent.current = sent.current.then(() => server.post("/cards", { open: [...next] })).catch(() => {});
    };
    return {
      names,
      turn: (name) => put((all) => all.delete(name) || all.add(name)),
      rename: (from, to) => {
        if (latest.current.has(from)) put((all) => all.delete(from) && all.add(to));
      },
    };
  }, [names, server]);
}
