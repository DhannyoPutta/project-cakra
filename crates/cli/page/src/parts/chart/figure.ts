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
  | { percent: number };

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

/** Where it is from left to right, and its value. */
type Point = [number, number | null];

export type Mark =
  | { is: "line" | "bars" | "dots"; series: number; points: Point[] }
  /** The lower and the upper edge. */
  | { is: "area"; series: number; points: [number, number | null, number | null][] }
  /** Bars without room between them, each for a range. */
  | { is: "bins"; series: number; bins: Bin[] }
  /** Each has a column of `across` and a row of `up`, which goes down here. */
  | { is: "cells"; cells: Cell[] }
  | { is: "rule"; is_upright: boolean; at: number; name: string };

export type Series = { name: string; colour: Hue };

export type Chart = { across: Axis; up: Axis; series: Series[]; marks: Mark[] };

export type Figure = {
  /** What is measured. */
  about: string;
  /** What it does not show. */
  left_out: string[];
  /** The values that matter most. Without any, those at the last place. */
  now: Said[];
} & (({ is: "chart" } & Chart) | { is: "nothing"; why: string });
