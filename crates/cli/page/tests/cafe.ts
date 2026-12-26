// The café example after a run, exactly as the server gave it.

import { readFileSync } from "node:fs";
import { join } from "node:path";
import { cardOf, wiresOf, type State } from "../src/state.ts";

export const cafeState = (): State =>
  JSON.parse(readFileSync(join(import.meta.dirname, "cafe.json"), "utf8"));

export function cafe(state = cafeState()) {
  const steps = new Map(state.steps!.map((step) => [step.name, step]));
  return {
    cards: state.steps!.map((step) => cardOf(step, steps, state.overall?.heaviest?.step ?? null, () => null)),
    wires: wiresOf(state),
  };
}
