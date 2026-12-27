// The earlier runs of the project, as the server says them (`crates/cli/src/board/past.rs`),
// and what stands about them on the page. Knows nothing of the page.

import type { Grade, Piece, Result, Standing, State } from "../state.ts";
import { count, large } from "../state.ts";

/** A run, or a version that somebody had before an older one came back. */
export type Past = {
  id: number;
  /** When it began, in seconds since 1970. */
  at: number;
  /** Such as `4 s`. Nothing if it never came to its end. */
  took: string | null;
  grade: Grade | null;
  /** Kept for good. */
  has_star: boolean;
  /** Not a run, but what was there before an older one came back. */
  is_kept: boolean;
};

export type Row = Past & {
  is_now: boolean;
  /** What is different from the run before, each in pieces. */
  changes: Piece[][];
  /** The steps that went wrong, with a word each. */
  bad: string[];
  values: { name: string; before: string | null; now: string }[];
};

export type Room = {
  taken: string;
  /** The part of it that belongs to runs with a star. */
  stars: string | null;
  limit: string | null;
  is_over: boolean;
};

export type List = {
  runs: Row[];
  has_more: boolean;
  /** How many there are in all. */
  count: number;
  /** There were runs, and nobody can look at them any more. */
  was_cleared: boolean;
  /** Whether there was time to read all values. */
  is_whole: boolean;
  room: Room;
};

/** The project as it was in a run. */
export type Then = State & { past: Past };

export const isThen = (state: State): state is Then => "past" in state;

/** The newer part of the list came again. What was shown below it stays. */
export function joined(old: List | null, next: List): List {
  const last = next.runs.at(-1);
  if (!old || !last || !next.has_more) return next;
  const from = old.runs.findIndex(({ id }) => id === last.id);
  const below = from < 0 ? [] : old.runs.slice(from + 1);
  return below.length === 0 ? next : { ...next, runs: [...next.runs, ...below], has_more: old.has_more };
}

/** With older ones below. */
export const longer = (old: List, next: List): List => ({
  ...next,
  runs: [...old.runs, ...next.runs.filter(({ id }) => id < (old.runs.at(-1)?.id ?? Infinity))],
  is_whole: old.is_whole && next.is_whole,
});

const two = (number: number) => String(number).padStart(2, "0");
const midnight = (date: Date) => new Date(date.getFullYear(), date.getMonth(), date.getDate());

/** Such as `today`, or `20 December`, seen from `now`. */
function dayOf(date: Date, now: Date): string {
  // Not every day has 24 hours.
  const ago = Math.round((midnight(now).getTime() - midnight(date).getTime()) / 86_400_000);
  if (ago === 0) return "today";
  if (ago === 1) return "yesterday";
  const year = date.getFullYear() === now.getFullYear() ? undefined : ("numeric" as const);
  return new Intl.DateTimeFormat("en-GB", { day: "numeric", month: "long", year }).format(date);
}

/** `whole` stands in a sentence, and `short` where there is little room. */
export function whenOf(at: number, now = new Date()): { day: string; time: string; whole: string; short: string } {
  const date = new Date(at * 1000);
  const [day, time] = [dayOf(date, now), `${two(date.getHours())}:${two(date.getMinutes())}`];
  const whole = /\d/.test(day) ? `${time} on ${day}` : `${time} ${day}`;
  return { day, time, whole, short: day === "today" ? time : whole };
}

/** The runs of each day, under its name. */
export function byDay(runs: Row[], now = new Date()): { day: string; runs: Row[] }[] {
  const days: { day: string; runs: Row[] }[] = [];
  for (const run of runs) {
    const day = large(whenOf(run.at, now).day);
    if (days.at(-1)?.day !== day) days.push({ day, runs: [] });
    days.at(-1)!.runs.push(run);
  }
  return days;
}

/** What is said below the list. */
export function roomWords({ count: all, room }: Pick<List, "count" | "room">): string {
  const of = room.limit === null ? ", without a limit" : ` of ${room.limit}`;
  const stars = room.stars === null ? "" : `, ${room.stars} of it for runs with a star`;
  return `${count(all, "run")}, ${room.taken}${of}${stars}`;
}

/** What came of a step in an earlier run, as a sentence. */
export function howItWent({ is, word, more }: Standing): string {
  switch (is) {
    case "data":
      return "This is data. It does not run.";
    case "inside":
      return `It ${more}, so it had no result of its own.`;
    case "unknown":
      return "The run was over before this step had its turn.";
    default:
      if (word === "done") return `It ran and took ${more}.`;
      if (word === "unchanged") return "Its earlier result still fit, so it did not run.";
      return `${large(word)}${more ? `: ${more}` : ""}.`;
  }
}

/** Why there is no result of a step to look at. */
export function whyNothingThen({ standing, results }: { standing: Standing; results: Result[] }): string {
  const isOver = standing.is === "up_to_date";
  if (isOver) return `The history does not keep ${results.length > 1 ? "these results" : "this result"} any more.`;
  return howItWent(standing);
}

/** What bringing a run back would do. */
export type Back = {
  /** Which question it is. */
  id: string;
  run: Past;
  changed: string[];
  new: string[];
  /** How many files with places of cards change. */
  cards: number;
  /** Files of the project now that the run did not have. They stay. */
  stays: string[];
  /** Files whose text the history does not have. */
  missing: string[];
  fits: string | null;
  is_empty: boolean;
};

export const listed = (names: string[]) =>
  names.map((name) => `\`${name}\``).join(", ").replace(/, ([^,]*)$/, " and $1");

/** What will be different, with names in `these`. */
export function backWords(back: Back): string[] {
  if (back.is_empty) return ["The project is the same as in this run, so there is nothing to bring back."];
  const one = (names: string[], single: string, many: string) =>
    names.length === 0 ? [] : [`${listed(names)} ${names.length === 1 ? single : many}`];
  const cards = back.cards > 0 ? ["The cards go back to where they were."] : [];
  return [
    [
      ...one(back.changed, "gets its old text.", "get their old texts."),
      ...one(back.new, "is not there now and comes back.", "are not there now and come back."),
      ...cards,
      ...(back.fits ? [`${back.fits}.`] : []),
    ].join(" "),
    ...one(back.stays, "is newer than this run and stays.", "are newer than this run and stay."),
    ...one(back.missing, "is not in the history, so it stays as it is.", "are not in the history, so they stay as they are."),
  ];
}

/** One line of a file. `cut` is where some are left out. */
export type Line = { is: "same" | "gone" | "new" | "cut"; text: string };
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
  lines?: Line[];
  more?: number;
};
export type Compared = { files: Changed[]; values: Value[]; results: Other[]; has_mistakes: boolean };

/** Which two. Without `other`, it is the project now. */
export type Pair = { one: number; other: number | null };

/** The result of a step, if it has more than one, or else the step. */
export const nameOf = ({ step, result }: { step: string; result: string | null }) =>
  result === null || result === "output" ? step : `${step}.${result}`;

export const isAllSame = ({ files, values, results }: Compared) =>
  files.length === 0 && results.length === 0 && values.every(({ is_same }) => is_same);
