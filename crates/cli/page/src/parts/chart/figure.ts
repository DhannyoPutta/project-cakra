// What a chart shows, in the numbers of the data. The engine counts it
// (`crates/engine/src/parts/figure.rs`), and `views/layers.ts` makes one from the layers of a card.

export const HUES = ["blue", "orange", "teal", "purple", "grey"] as const;
export type Hue = (typeof HUES)[number];

/** A value. The page writes numbers, because the user can say how. */
export type Val =
  | number
  | string
  /** So many out of so many, and of which whole that is, such as `row`. */
  | { count: number; all: number; of: string }
  | { percent: number }
  | { from: number; to: number }
  /** In milliseconds since 1970. */
  | { time: number; is_day: boolean };

export type Said = { name: string; value: Val };

export type Axis = { name: string | null } & (
  /** Nothing for an end stands for as far as the marks go. */
  | { is: "number"; from: number | null; to: number | null; is_whole: boolean }
  /** In milliseconds since 1970. */
  | { is: "time"; is_day: boolean }
  /** One place for each. Marks count them from 0. */
  | { is: "words"; words: string[] }
);

export type Bin = { from: number; to: number; value: number; said: Said[] };

export type Cell = {
  across: number;
  up: number;
  tone: "main" | "wrong";
  /** How strong its colour is, from 0 to 1. */
  strength: number;
  /** What stands in it, one below the other. */
  words: Val[];
  name: string;
  said: Said[];
};

/** The middle half of many numbers, how far the others go, and those beyond that. */
export type Spread = {
  at: number;
  low: number;
  from: number;
  middle: number;
  to: number;
  high: number;
  far: number[];
  said: Said[];
};

export type Length = { up: number; value: number; said: Said[] };

/** What the weakest and the strongest colour stand for. */
export type Ramp = { from: number; to: number; name: string };

/** Where it is from left to right, and its value. */
export type Point = [number, number | null];

export type Mark =
  | {
      is: "line";
      series: number;
      points: Point[];
      /** How many rows each point is made of, if that does not say itself. */
      rows?: number[];
      /** What each point says, if it is more than its value. */
      said?: Said[][];
      is_dashed?: boolean;
      /** Only helps to read the others, and does not answer the pointer. */
      is_guide?: boolean;
    }
  | { is: "bars"; series: number; points: Point[]; rows?: number[] }
  /** With what each one is, or nothing. */
  | { is: "dots"; series: number; points: Point[]; names?: string[] }
  /** The lower and the upper edge. */
  | { is: "area"; series: number; points: [number, number | null, number | null][] }
  /** Bars without room between them, each for a range. */
  | { is: "bins"; series: number; bins: Bin[] }
  | { is: "boxes"; series: number; boxes: Spread[] }
  /** Lying bars, one in each row of an `up` with words, which goes down. */
  | { is: "lengths"; series: number; lengths: Length[] }
  /** Each has a column of `across` and a row of `up`, which goes down here. */
  | { is: "cells"; cells: Cell[]; ramp?: Ramp }
  | { is: "rule"; is_upright: boolean; at: number; name: string; is_event?: boolean };

export type MarkOf<Is extends Mark["is"]> = Extract<Mark, { is: Is }>;

export type Series = { name: string; colour: Hue };

export type Chart = {
  across: Axis;
  up: Axis;
  /** How bars at the same place stand to each other. */
  bars?: "beside" | "stacked" | "shares";
  /** Whether the pointer means all at its place, or only the nearest mark. */
  answers?: "place" | "nearest";
  series: Series[];
  marks: Mark[];
};

/** One large number, and what it is held against. */
export type Large = {
  value: Val;
  change: { by: Val; is_more: boolean | null; on: Val } | null;
  line: { across: Axis; points: Point[] } | null;
  goal: number | null;
};

export type Figure = {
  /** What is measured. */
  about: string;
  /** What it does not show. */
  left_out: string[];
  /** The values that matter most. Without any, those at the last place. */
  now: Said[];
} & (({ is: "chart" } & Chart) | ({ is: "number" } & Large) | { is: "nothing"; why: string });
