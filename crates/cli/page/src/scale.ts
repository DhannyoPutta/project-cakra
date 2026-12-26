// The line of weights: where the grades begin on it, and where each step stands. The terminal
// draws the same line (`weight_line` in `crates/cli/src/preflight.rs`).

import type { Grade, Step } from "./state.ts";

/** It goes from 1 kB to 1 PB of work, in powers of ten. The grades begin at the limits of D20. */
const [LEAST, MOST] = [3, 15];
const LIMITS: [Grade, number, number][] = [
  ["light", LEAST, 9],
  ["medium", 9, 11],
  ["heavy", 11, 13],
  ["extreme", 13, MOST],
];

/** Each grade with its part of the line, in percent. */
export const BANDS = LIMITS.map(([grade, from, to]) => ({
  grade,
  width: (100 * (to - from)) / (MOST - LEAST),
}));

export type Mark = {
  name: string;
  work: string;
  grade: Grade;
  /** From 0 at the left end to 100 at the right one. */
  at: number;
  isGuess: boolean;
  isHeaviest: boolean;
};

/** One for each step whose weight is known. The heaviest comes last, so it lies on top. */
export function marksOf(steps: readonly Step[], heaviest: string | null): Mark[] {
  const marks = steps.flatMap(({ name, weight }) => {
    if (weight === null) return [];
    const { work, grade, bytes, by } = weight;
    const isHeaviest = name === heaviest;
    return [{ name, work, grade, at: placeOf(bytes), isGuess: by === "guess", isHeaviest }];
  });
  return marks.sort((a, b) => Number(a.isHeaviest) - Number(b.isHeaviest));
}

function placeOf(bytes: number): number {
  const power = Math.min(MOST, Math.max(LEAST, Math.log10(Math.max(bytes, 1))));
  return (100 * (power - LEAST)) / (MOST - LEAST);
}
