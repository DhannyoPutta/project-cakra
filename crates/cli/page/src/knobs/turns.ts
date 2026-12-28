// Values that somebody chose on a card or in the Setup tab. They show at once, and the project
// file has them a moment later. Whoever clicks an arrow ten times wants the last value, so only
// one is on its way at a time.

import { useEffect, useReducer, useRef } from "../react.ts";
import type { Send } from "../change.ts";
import type { Step } from "../state.ts";
import { isSame, withValue, type Turn } from "./knobs.ts";

type Wanted = {
  step: string;
  name: string;
  value: string | null;
  is: "new" | "sent" | "done";
  /** How often the project had been looked at when the file had it. */
  looks: number;
};

/** A look can begin before the file has the value and end after that. The one after it knows. */
const LOOKS = 2;

/** Leaving a field with a click on Run sends its value first, and the answer can be there before
 * the click is. So a refusal still counts for a moment, in milliseconds. */
const JUST_NOW = 1500;

const keyOf = (step: string, name: string) => JSON.stringify([step, name]);

export type Turns = {
  turn: Turn;
  /** The same steps with the values as they will be. */
  apply: (steps: Step[]) => Step[];
  /** When the project file has all of them. Gives why one was refused just now, or nothing. */
  settled: () => Promise<string | null>;
};

/** `looks` is how often the project was looked at, and `say` tells why one was refused. */
export function useTurns(steps: Step[], looks: number, send: Send, say: (why: string) => void): Turns {
  const wanted = useRef(new Map<string, Wanted>());
  /** The last ones that the project file took and the project does not say yet. */
  const taken = useRef(new Map<string, Wanted>());
  const busy = useRef(new Map<string, Promise<void>>());
  const refusal = useRef({ why: "", at: -Infinity });
  const looked = useRef(looks);
  looked.current = looks;
  const sender = useRef(send);
  sender.current = send;
  const [, draw] = useReducer((times: number) => times + 1, 0);

  const push = async (key: string) => {
    for (let one = wanted.current.get(key); one?.is === "new"; one = wanted.current.get(key)) {
      one.is = "sent";
      const { step, name, value } = one;
      const why = await sender.current({ do: "turn", step, name, value });
      if (why !== null) refusal.current = { why, at: performance.now() };
      if (why === null) {
        one.is = "done";
        one.looks = looked.current;
        taken.current.set(key, one);
      }
      if (why === null || wanted.current.get(key) !== one) continue;
      const last = taken.current.get(key);
      if (last) wanted.current.set(key, last);
      else wanted.current.delete(key);
      draw();
      say(why);
    }
    busy.current.delete(key);
  };

  const turn = useRef<Turn>((step, name, value) => {
    const key = keyOf(step, name);
    wanted.current.set(key, { step, name, value, is: "new", looks: 0 });
    if (!busy.current.has(key)) busy.current.set(key, push(key));
    draw();
  });

  // The project says it now, so it can say something else later.
  useEffect(() => {
    for (const { name: step, setup } of steps) {
      for (const knob of setup.knobs) {
        const key = keyOf(step, knob.name);
        const one = taken.current.get(key);
        if (!one) continue;
        const isThere = isSame(knob, withValue(knob, one.value).value, knob.value);
        if (!isThere && looks < one.looks + LOOKS) continue;
        taken.current.delete(key);
        if (wanted.current.get(key) !== one) continue;
        wanted.current.delete(key);
        draw();
      }
    }
  }, [steps, looks]);

  return {
    turn: turn.current,
    apply: (steps) => (wanted.current.size === 0 ? steps : steps.map((step) => withWanted(step, wanted.current))),
    settled: async () => {
      while (busy.current.size > 0) await Promise.all(busy.current.values());
      const { why, at } = refusal.current;
      return performance.now() - at < JUST_NOW ? why : null;
    },
  };
}

function withWanted(step: Step, wanted: ReadonlyMap<string, Wanted>): Step {
  const knobs = step.setup.knobs.map((knob) => {
    const one = wanted.get(keyOf(step.name, knob.name));
    return one ? withValue(knob, one.value) : knob;
  });
  const isSameStep = knobs.every((knob, i) => knob === step.setup.knobs[i]);
  return isSameStep ? step : { ...step, setup: { ...step.setup, knobs } };
}
