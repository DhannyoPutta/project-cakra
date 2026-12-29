// Where everything of a chart is, in pixels, and what the pointer can find there. Knows nothing of
// the page.

import type { Part } from "./closer.ts";
import type { Chart, Point, Said } from "./figure.ts";
import { bandsOf } from "./bands.ts";
import { belowOfEach } from "./below.ts";
import { calendarOf } from "./calendar.ts";
import { fallsOf } from "./falls.ts";
import { fieldOf } from "./field.ts";
import { fitsOf } from "./fits.ts";
import { forestOf } from "./forest.ts";
import { gridOf } from "./grid.ts";
import { hillsOf } from "./hills.ts";
import { joinsOf } from "./joins.ts";
import { lengthsOf } from "./lengths.ts";
import { movesOf } from "./moves.ts";
import { networkOf } from "./network.ts";
import { pairsOf } from "./pairs.ts";
import { panelsOf } from "./panels.ts";
import { ranksOf } from "./ranks.ts";
import { ridgesOf } from "./ridges.ts";
import { ringOf } from "./ring.ts";
import { sankeyOf } from "./sankey.ts";
import { scaledOf } from "./scaled.ts";
import { stagesOf } from "./stages.ts";
import { swarmsOf } from "./swarms.ts";
import { threadsOf } from "./threads.ts";
import { treeOf } from "./tree.ts";
import { tilesOf } from "./tiles.ts";
import { timelineOf } from "./timeline.ts";

export type Spot = { x: number; y: number };
export type Box = Spot & { wide: number; high: number };

export type Shape =
  | { is: "line" | "dashes" | "longDashes" | "signs" | "hollow" | "area" | "bars" | "boxes" | "whiskers" | "middles" | "far" | "reaches" | "specks" | "wells" | "bubbles" | "hexagons" | "streams" | "threads" | "looseThreads" | "scales" | "upright"; path: string; colour: string; thick?: number; /** Nothing of it is drawn outside. */ window?: Box }
  | { is: "rule" | "event"; path: string; colour?: string }
  | { is: "zone"; path: string; colour: string }
  | { is: "cell"; box: Box; fill: string; ink: string; words: string[] }
  /** So many points that single ones cannot be told apart. */
  | { is: "cloud"; spots: Spot[]; colour: string }
  /** Many cells without room between them: the edges of the columns from left to right, those of the
   * rows from the lowest on, and the colours column by column. */
  | { is: "field"; across: number[]; up: number[]; fills: string[] };

export type Label = {
  x: number;
  y: number;
  words: string;
  anchor: "start" | "middle" | "end";
  /** As strong as the words of the page. The others are soft. */
  isClear?: boolean;
  /** Can lie on a mark, and has an edge to be read there too. */
  isOver?: boolean;
  /** On something with a colour: one that is easy to read there. */
  ink?: string;
  /** Not as strong as others there. */
  isCalm?: boolean;
};

/** What the box beside the pointer says. */
export type Told = { head: string; rows: { name: string; words: string; colour?: string }[] };

/** Something that the pointer or the arrow keys can choose. */
export type Hit = {
  /** Where the pointer means it. Without one, it is a dot, and the nearest one counts. */
  area: Box | null;
  /** Whether the pointer is on it, if it has a size and is no box. Of several, the smallest counts. */
  on?: { size: number; has: (x: number, y: number) => boolean };
  /** How far away it is from the pointer, if it is a line. Without it, its place counts. */
  far?: (x: number, y: number) => number;
  /** Whether it is there too, if it is not the whole box. */
  isIn?: (x: number, y: number) => boolean;
  /** Where the box with the values stands beside it. */
  at: Spot;
  /** The box stands below it, because what matters is above. */
  isBelow?: boolean;
  /** What is drawn again to show which one it is. Of what is `lit`, the rest of the chart gets dark. */
  chosen: { is: "place"; spots: (Spot & { colour: string })[] } | { is: "box"; box: Box } | { is: "path"; path: string } | { is: "dot"; colour: string } | { is: "lit"; shapes: Shape[]; labels: Label[] };
  tell: () => Told;
  /** The two numbers of its row, if it stands for a single one. */
  row?: Point;
};

/** Gives what else a row has. */
export type AskRow = (row: Point, signal: AbortSignal) => Promise<Said[]>;

export type Plot = {
  width: number;
  height: number;
  /** Where the lines across end. */
  right: number;
  top: number;
  bottom: number;
  /** How high each line across is. */
  lines: number[];
  labels: Label[];
  shapes: Shape[];
  /** Nothing is drawn outside of it, if somebody chose where the scales end. */
  window?: Box;
  opacity?: number;
  /** What is between two places from left to right, to look at only that. Nothing if that is
   * everything or almost nothing. */
  partOf?: (one: number, other: number) => Part | null;
  /** What a drawn line stands for, above the chart. It is so wide and 10 high. */
  key?: { wide: number; path: string; colour: string; words: string; isDashed?: boolean } | undefined;
  /** What nobody could see otherwise, such as where the axes end. Stands below the title. */
  says?: string;
  /** Worked out only when somebody comes near. */
  hits: () => Hit[];
  /** So near a dot has to be to count, in pixels. */
  reach: number;
  /** What the line below says if the figure does not. */
  newest: () => Said[];
};

/** Points of a line stand farther apart than those of a cloud. */
export const REACH = { dot: 14, line: 40 };
export const NOTHING = "There is nothing to draw yet, because no row has a number.";

/** All of a chart, or why there is none. `hidden` are the series that somebody left out. */
export function plotOf(chart: Chart, width: number, height: number, hidden: ReadonlySet<number> = new Set()): Plot | string {
  height = chart.finish?.height ?? height;
  const marks = chart.marks.filter((mark) => !("series" in mark) || !hidden.has(mark.series));
  const cells = marks.find((mark) => mark.is === "cells");
  if (cells) return gridOf(chart, cells, width);
  for (const mark of marks) {
    switch (mark.is) {
      case "lengths":
      case "drops": return lengthsOf({ ...chart, marks }, width);
      case "stages": return stagesOf(chart, mark, width);
      case "moves": return movesOf(chart, mark, width);
      case "estimates": return forestOf(chart, mark, width);
      case "streams": return sankeyOf(chart, mark, width, height);
      case "falls": return fallsOf(chart, mark, width, height);
      case "slices": return ringOf(chart, mark, width, height);
      case "joins": return joinsOf({ ...chart, marks }, mark, width);
      case "links": return networkOf(chart, mark, width);
      case "tree": return treeOf(chart, mark, width);
      case "tiles": return tilesOf(chart, mark, width, height);
      case "bands": return bandsOf(chart, mark, width, height);
      case "pairs": return pairsOf(chart, mark, width);
      case "days": return calendarOf(chart, mark, width);
      case "ridges": return ridgesOf(chart, mark, width);
      case "ranks": return ranksOf({ ...chart, marks }, width);
      case "fit": return fitsOf({ ...chart, marks }, width);
      case "swarms": return swarmsOf(chart, mark, width);
      case "field": return fieldOf(chart, mark, width, height);
      case "hills": return hillsOf(chart, mark, width, height);
      case "spans": return timelineOf({ ...chart, marks }, width);
    }
  }
  if (chart.is_below) return belowOfEach({ ...chart, marks }, width, height);
  if (marks.some(({ is }) => is === "threads")) return threadsOf({ ...chart, marks }, width, height);
  if (chart.is_split) return panelsOf(chart, width);
  return scaledOf({ ...chart, marks }, width, height);
}
