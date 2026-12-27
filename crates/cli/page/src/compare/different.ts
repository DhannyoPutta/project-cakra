// How two versions of a file or of a result differ, as the server says it
// (`crates/cli/src/board/compared.rs`). Knows nothing of the page.

import type { Result } from "../state.ts";

/** One line of a file. `cut` is where some are left out that are the same, and `more` says that
 * others are too many to show. */
export type Line = { is: "same" | "gone" | "new" | "cut" | "more"; text: string };
export type Changed = { file: string; only: "before" | "now" | null; lines: Line[] | null };
export type Value = { step: string; result: string; before: string; now: string; is_same: boolean };
type Cells = (string | null)[] | null;
/** How a result differs. Which fields there are depends on `is`. */
export type Other = {
  step: string;
  result: string | null;
  shows: Result["shows"] | null;
  is: string;
  words: string;
  notes: string[];
  before?: string;
  now?: string;
  key?: string[];
  columns?: string[];
  are_numbers?: boolean[];
  rows?: { key: Cells; before: Cells; now: Cells }[];
  /** How many rows both tables have. */
  all?: [before: number, now: number];
  lines?: Line[];
  more?: number;
};

/** The result of a step, if it has more than one, or else the step. */
export const nameOf = ({ step, result }: { step: string; result: string | null }) =>
  result === null || result === "output" ? step : `${step}.${result}`;
