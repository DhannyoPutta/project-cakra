// Changes what the project file says. The program does it and keeps everything else in the file
// as it is. If it would break something, it says why, and nothing is different.

import { useRef, useState } from "./react.ts";
import { useServer } from "./at.ts";
import { Refusal } from "./server.ts";
import { saveAll, type Edits } from "./code/Code.tsx";
import type { Place } from "./canvas/layout.ts";

export type NewKind = "sql" | "python" | "program";

/** Where a wire begins. Of a choice, `result` is the answer. */
export type From = { step: string; result: string | null };

/** One thing that somebody did (`crates/engine/src/edit/steps.rs`). */
export type Change =
  | { do: "add_step"; name: string; kind: NewKind; from: From | null }
  | { do: "add_data"; name: string; data: string }
  | { do: "connect"; step: string; from: From }
  | { do: "disconnect"; step: string; input: string | null; from: From }
  | { do: "input"; step: string; input: string; name: string; from: From }
  | { do: "rename"; step: string; name: string }
  | { do: "delete"; step: string }
  | { do: "give"; step: string; result: string | null; name: string; kind: string }
  | { do: "give_not"; step: string; result: string }
  | { do: "set"; step: string; setting: string | null; name: string; value: string | null }
  | { do: "unset"; step: string; setting: string }
  /** Without a value, it is what the code says. */
  | { do: "turn"; step: string; name: string; value: string | null }
  | { do: "may"; step: string; what: "network" | "gpu"; is_on: boolean }
  | { do: "locate"; step: string; data: string };

/** `place` is for the card of a new step. Gives why nothing was changed, or nothing if it was. */
export type Send = (change: Change, place?: Place | null) => Promise<string | null>;

export type Changes = {
  send: Send;
  /** Brings back what the last delete took away. Gives why that is not possible, or nothing.
   * If it is not over, it can work the next time. */
  undo: (id: number) => Promise<{ why: string; isOver: boolean } | null>;
  /** When all that is on its way is done. Gives why something of it was refused, or nothing. */
  settled: () => Promise<string | null>;
  /** How the last one went. */
  is: "saved" | "saving" | "refused";
};

/** `edits` is all that somebody types about steps. `onGone` hears of each delete, with the number
 * that takes it back. */
export function useChanges(edits: Edits[], onGone: (change: Change, id: number) => void): Changes {
  const { change, undo } = useServer();
  const [is, setIs] = useState<Changes["is"]>("saved");
  // One after the other, so that each is about what the one before left.
  const last = useRef<Promise<string | null>>(Promise.resolve(null));
  const waiting = useRef(0);
  const next = async (work: () => Promise<string | null>) => {
    waiting.current += 1;
    setIs("saving");
    const done = last.current.then(work);
    const answer = done.catch((error: unknown) => (error instanceof Error ? error.message : String(error)));
    last.current = answer;
    const why = await answer;
    waiting.current -= 1;
    if (waiting.current === 0) setIs(why === null ? "saved" : "refused");
    return why;
  };
  const send: Send = (what, place = null) =>
    next(async () => {
      // What is typed belongs to the step that has the name now.
      const isGone = what.do === "rename" || what.do === "delete";
      const why = isGone ? await saveAll(edits, (step) => step === what.step) : null;
      if (why !== null) return why;
      const id = await change(what, place);
      if (isGone) for (const one of edits) one.forget(what.step);
      if (id !== null) onGone(what, id);
      return null;
    });
  const settled = async () => {
    let refused: string | null = null;
    while (waiting.current > 0) refused = (await last.current) ?? refused;
    return refused;
  };
  return {
    send,
    undo: async (id) => {
      let isOver = false;
      const why = await next(async () => {
        try {
          await undo(id);
        } catch (error) {
          isOver = error instanceof Refusal && ["over", "stranger"].includes(error.error);
          throw error;
        }
        return null;
      });
      return why === null ? null : { why, isOver };
    },
    is,
    settled,
  };
}
