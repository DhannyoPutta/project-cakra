// What a chart shows, in the numbers of the data. The engine counts it
// (`crates/engine/src/parts/figure.rs`), and `views/layers.ts` makes one from the layers of a card.

export const HUES = ["blue", "orange", "teal", "purple", "grey"] as const;
export type Hue = (typeof HUES)[number];

/** A value. The page writes numbers, because the user can say how. */
export type Val =
  | number
  | string
  /** How many rows. No format for the values changes it. */
  | { rows: number }
  /** So many out of so many, and of which whole that is, such as `row`. */
  | { count: number; all: number; of: string; is_amount?: boolean }
  | { percent: number }
  | { from: number; to: number }
  /** In milliseconds since 1970. */
  | { time: number; is_day: boolean };

export type Said = { name: string; value: Val };

/** What somebody can want of an axis (`look.ts`). */
type OwnAxis = {
  /** Whether its name stands beside it, because somebody gave it one. */
  is_named?: boolean;
  ticks?: number[];
  format?: string;
  /** Each step is ten times as large as the one before. */
  is_log?: boolean;
};

export type Axis = { name: string | null } & OwnAxis & (
  /** Nothing for an end stands for as far as the marks go. */
  | { is: "number"; from: number | null; to: number | null; is_whole: boolean }
  /** In milliseconds since 1970. */
  | { is: "time"; is_day: boolean; from?: number | null; to?: number | null }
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
  /** The amount itself, if somebody chose the colours for it. */
  amount?: number;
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
  /** Of a violin, how wide it is at which number, from 0 to 1. */
  curve?: [number, number][];
  said: Said[];
};

/** Without a number there was no row on that day, which is not the same as 0. */
export type Day = { at: number; value: number | null; said: Said[] };
export type Span = { up: number; from: number; to: number; said: Said[] };
/** Where it is from left to right, and how high. */
export type Ridge = { up: number; points: [number, number][]; said: Said[] };

export type Length = { up: number; value: number; said: Said[] };
/** From where to where the end of the bar in this row could be. */
export type Reach = { up: number; from: number; to: number };
/** Two values of one row. */
export type Move = { up: number; before: number; after: number; said: Said[] };
/** A bar that begins where the one before it ends. */
export type Fall = { series: number; at: number; from: number; to: number; said: Said[] };
export type Slice = { series: number; value: number; said: Said[] };
/** A box as large as its amount. `strength` is how much it is of the largest one. */
export type Tile = { up: number; value: number; strength: number; is_rest: boolean; said: Said[] };
/** Rows of a table that follow each other, and how many are empty in each column of `across`. */
export type Band = { first: number; rows: number; empty: number[] };

/** The places of one group, such as 1 for the one that is ahead, with what each says. */
export type Rank = { up: number; points: [at: number, place: number][]; said: Said[][] };

/** How well the rows of one group fit it, from -1 to 1, the best one first. Of many rows, `values`
 * has only some, evenly apart. */
export type Fit = { rows: number; average: number; values: number[]; said: Said[] };

/** How much each value of one thing added to a guess. `strength` goes from 0 for a low value to 1. */
export type Swarm = { up: number; points: { adds: number; value: number | null; strength: number | null }[] };

/** Colours on a grid without room between the cells. `quieter` is how many decibels each cell is under
 * the loudest one, column by column from the lowest row on, and never more than `quietest`. */
export type Field = {
  from: number; wide: number; columns: number;
  low: number; high: number; rows: number;
  quieter: number[]; quietest: number;
  unit: string;
};

type Ring = [number, number][];
/** All that is higher than a line on a map: the edges of that ground, where one inside another is a
 * hole, and the line itself, which does not go along the edges of the map. */
export type Hill = { level: number; edges: Ring[]; lines: Ring[] };
/** `values` are the numbers at each place, row by row from the lowest on, and `top` is the place of
 * the highest one. The ground has the colour of what is under the first line. */
export type Hills = {
  hills: Hill[]; ground: Ring[];
  across: number[]; up: number[]; values: (number | null)[];
  top: number; ramp: Ramp;
};

/** A number, and from where to where the true one could be. `is_overall` is made of all the others. */
export type Estimate = { up: number; value: number; from: number; to: number; is_overall: boolean; said: Said[] };

/** Somewhere that things come from or go to: its name, how many steps from the beginning, and how
 * much comes to it or goes on. */
export type Place = { up: number; stage: number; value: number; colour: Paint; said: Said[] };
/** What goes from one place to another one. */
export type Stream = { from: number; to: number; value: number; said: Said[] };

/** What the weakest and the strongest colour stand for. */
export type Ramp = {
  from: number;
  to: number;
  /** Where the colours change from what is below it to what is above it, such as 0. */
  middle?: number;
  name: string;
};

/** One column of the small charts, and how often which numbers come in it. */
export type Column = { name: string; bins: Bin[] };

/** Where something goes from a place, and how much, to the right and up. */
export type Arrow = { at: number; value: number; right: number; up: number; said: Said[] };

/** Two branches that meet, and how far apart they are. Each begins at a word of `up` or in the middle
 * of the join before. */
export type Join = { name: string; branches: [Branch, Branch]; at: number; colour: Paint; said: Said[] };
type Branch = { up: number; from: number; colour: Paint };

/** A question, or a result where no question follows. `parent` is the place of the one above it. */
export type Node = {
  text: string;
  parent: number | null;
  level: number;
  /** The answer that leads to it, if there are two. */
  way: string;
  is_result: boolean;
  /** Which series it says. */
  series: number | null;
  /** What it really says, where its series is made of several. */
  says?: string;
  amount: number | null;
  /** How sure it is, from 0 to 1. */
  score: number | null;
  /** So many under it are not shown. */
  below: number;
  said: Said[];
};

/** Somebody with links. Its name is a word of `up`, and its place is from 0 to 1, to the right and down. */
export type Knot = { up: number; series: number; across: number; down: number; value: number; said: Said[] };

/** A circle, and how much its area stands for. */
export type Bubble = { at: number; value: number; size: number; name: string };
/** The middle of one, and how many rows are in it. */
export type Hexagon = { at: number; value: number; rows: number };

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
      /** Down to nothing. Several of them can stand on each other, like bars. */
      is_filled?: boolean;
      /** Each value holds until the next place. */
      is_steps?: boolean;
      /** Its steps come down from 100%, and not up from nothing. */
      is_falling?: boolean;
      /** Only helps to read the others, and does not answer the pointer. */
      is_guide?: boolean;
    }
  | { is: "bars"; series: number; points: Point[]; rows?: number[] }
  /** With what each one is, or nothing. */
  | {
      is: "dots";
      series: number;
      points: Point[];
      names?: string[];
      /** What each point says, if it is more than its two numbers. */
      said?: Said[][];
      /** Where the engine has them, if somebody moved them. */
      homes?: Point[];
    }
  /** The lower and the upper edge. */
  | {
      is: "area";
      series: number;
      points: [number, number | null, number | null][];
      /** Both edges hold until the next place. */
      is_steps?: boolean;
      /** It belongs to a line that says it too, so it does not answer the pointer. */
      is_guide?: boolean;
    }
  /** Bars without room between them, each for a range. */
  | { is: "bins"; series: number; bins: Bin[] }
  /** A `middle` is only the median, for points that are drawn themselves. A `range` is a dot at the
   * middle, on a line from the lowest to the highest. */
  | { is: "boxes"; series: number; boxes: Spread[]; style?: "box" | "violin" | "candle" | "middle" | "range" }
  /** Lying bars, one in each row of an `up` with words, which goes down. Those of several series
   * stand below each other in it. */
  | { is: "lengths"; series: number; lengths: Length[] }
  | { is: "reaches"; reaches: Reach[] }
  /** The same with a dot at the end of a thin line. */
  | { is: "drops"; series: number; lengths: Length[] }
  /** The same, one after the other. The first thing that each says is its share of the one before. */
  | { is: "stages"; series: number; lengths: Length[] }
  /** Of the two series, the first one is before and the second one after. */
  | { is: "moves"; moves: Move[] }
  | { is: "falls"; falls: Fall[] }
  /** A ring, with `all` of `name` in its middle. */
  | { is: "slices"; slices: Slice[]; all: number; name: string }
  | { is: "tiles"; series: number; tiles: Tile[] }
  | { is: "bands"; bands: Band[] }
  /** One in each row of an `up` with words. In a ratio, nothing differs at 1 and not at 0. */
  | { is: "estimates"; series: number; estimates: Estimate[]; is_ratio: boolean }
  /** The words of `up` are the names of the places. */
  | { is: "streams"; series: number; places: Place[]; streams: Stream[] }
  /** A line for each group through its places, the first one on top. */
  | { is: "ranks"; series: number; ranks: Rank[] }
  /** One for each group. They stand below each other, with a thin lying bar for each row. */
  | ({ is: "fit"; series: number } & Fit)
  /** Points in each row of `up`, beside each other where they would lie on each other. */
  | { is: "swarms"; swarms: Swarm[]; adds: string; value: string }
  | ({ is: "field" } & Field)
  | ({ is: "hills" } & Hills)
  /** Each has a column of `across` and a row of `up`, which goes down here. */
  | { is: "cells"; cells: Cell[]; ramp?: Ramp }
  /** Small charts of each column against each other one, with bars where one meets itself. Each
   * row has its number in every column. */
  | { is: "pairs"; series: number; columns: Column[]; rows: (number | null)[][] }
  /** `size` is the name of what is larger for more. */
  | { is: "bubbles"; series: number; bubbles: Bubble[]; size: string }
  | { is: "arrows"; series: number; arrows: Arrow[] }
  | { is: "joins"; series: number; joins: Join[] }
  /** `of` is what the amounts count. */
  | { is: "tree"; nodes: Node[]; of: string }
  /** Dots with lines between them. */
  | { is: "links"; knots: Knot[]; links: Stream[] }
  /** Rows of a group as lines over upright scales, one for each word of `across`. Each list has a
   * number for each scale, and `middles` are the medians of `numbers` rows. */
  | { is: "threads"; series: number; ends: [number, number][]; middles: (number | null)[]; rows: number; numbers: number[]; lines: (number | null)[][] }
  /** `wide` is from one to the next, and `high` from one to the next but one above it. */
  | { is: "hexagons"; name: string; hexagons: Hexagon[]; wide: number; high: number; all: number; ramp: Ramp }
  /** One cell for each day, in weeks from left to right. */
  | { is: "days"; days: Day[]; ramp: Ramp }
  /** Lying bars from one time to another. */
  | { is: "spans"; series: number; spans: Span[] }
  /** Curves below each other. */
  | { is: "ridges"; series: number; ridges: Ridge[] }
  /** The day on which somebody looks at it. */
  | { is: "today" }
  /** To a place, and down from there. */
  | { is: "corner"; series: number; at: number; up: number; name: string }
  /** `is_own` is one that somebody drew, and its name says all. */
  | { is: "rule"; is_upright: boolean; at: number; name: string; is_event?: boolean; is_own?: boolean; colour?: Paint }
  /** A shaded range through the whole chart. Without an end, it goes on. */
  | { is: "zone"; is_upright: boolean; from: number | null; to: number | null; name: string; colour: Paint }
  | { is: "note"; at: number; up: number; text: string };

export type MarkOf<Is extends Mark["is"]> = Extract<Mark, { is: Is }>;

/** A colour of the theme by its name, or one with six digits that a person chose. */
export type Paint = string;
export type Sign = "dot" | "ring" | "square" | "triangle" | "cross";
export type Series = {
  name: string;
  colour: Paint;
  /** What stands beside the name, such as how good a model is. */
  note?: string;
  sign?: Sign;
  is_dashed?: boolean;
};

/** Colours for amounts. With `middle`, what is far below it has the colour `below`. */
export type Amounts = { colour?: Paint; below?: Paint; middle?: number };

/** What somebody wants of the chart as a whole (`look.ts`). */
export type Finish = {
  height?: number;
  grid?: boolean;
  legend?: "top" | "right" | "bottom" | "none";
  values?: boolean;
  thick?: number;
  opacity?: number;
  format?: string;
  /** The colours of single words on the axis, by their place. */
  tints?: Map<number, Paint>;
  amounts?: Amounts;
};

export type Chart = {
  across: Axis;
  up: Axis;
  /** How bars at the same place stand to each other. */
  bars?: "beside" | "stacked" | "shares";
  /** Whether the pointer means all at its place, or only the nearest mark. */
  answers?: "place" | "nearest";
  /** Each series has a small chart of its own, all with the same axes. */
  is_split?: boolean;
  /** Each line has a row of its own below the one before, and all bars together have the last one.
   * All rows have the same scale. */
  is_below?: boolean;
  /** The numbers that go up are percentages, and are written so, or those on both axes. */
  percent?: "up" | "both";
  /** What the bars measure, if each series is a group. */
  what?: string;
  series: Series[];
  marks: Mark[];
  finish?: Finish;
};

export type Shows =
  | { is: "value"; value: Val; weight: "plain" | "strong" | "soft" }
  /** There is a row, but no value in it. */
  | { is: "empty" }
  /** There is nothing that could have a value. */
  | { is: "none" }
  /** From one part of the width to another one, both from 0 to 1. */
  | { is: "bar"; from: number; to: number }
  | { is: "bins"; across: Axis; bins: Bin[] }
  /** A stronger colour for more. */
  | { is: "amount"; value: number; strength: number };
/** `said` is what the pointer says, if that is more than what stands there. */
export type SheetCell = Shows & { said?: Said[] };
export type Head = { name: string; is_number: boolean; is_all?: boolean };
export type SheetRow = { name: string; kind: "plain" | "all" | "changed" | "gone" | "new"; cells: SheetCell[] };
/** A table to read. Its first column says what each row is, and is not in the cells. */
export type Sheet = { heads: Head[]; rows: SheetRow[]; format?: string; amounts?: Amounts & { from?: number; to?: number } };

/** One large number, and what it is held against. */
export type Large = {
  value: Val;
  change: { by: Val; is_more: boolean | null; on: Val } | null;
  line: { across: Axis; points: Point[] } | null;
  goal: number | null;
  format?: string;
};

/** What a mark in a text or an image says. */
export type Label = { series: number; said: Said[] };

/** What the marks are, and what one of them is called, such as `kind`. */
type Marked = { series: Series[]; kind: string; legend?: Finish["legend"] };

/** A text cut at its marks. */
export type MarkedText = Marked & { pieces: { text: string; mark?: Label }[] };

/** A rectangle, from the upper left corner of the image on. */
export type ImagePlace = { left: number; top: number; right: number; bottom: number } & Label;
/** A line in the pixels of the image, and how long it is in the unit of `measure`. */
export type Measured = { x1: number; y1: number; x2: number; y2: number; value: number } & Label;
/** Without a `file`, the result is the image. Of its lines, the longest one comes first. */
export type Image = { file: string | null; name: string; said: Said[]; places: ImagePlace[]; lines?: Measured[] };
/** Images of the result `of`, beside each other, or one with marks in it. */
export type Images = Marked & { of: string; images: Image[]; unit: "pixels" | "shares"; /** How much of `unit` one pixel is, for lines. */ measure?: { each: number; unit: string } };

export type Figure = {
  /** What is measured. */
  about: string;
  /** What it does not show. */
  left_out: string[];
  /** The values that matter most. Without any, those at the last place. */
  now: Said[];
} & (({ is: "chart" } & Chart) | ({ is: "number" } & Large) | ({ is: "table" } & Sheet) | ({ is: "text" } & MarkedText) | ({ is: "images" } & Images) | { is: "nothing"; why: string });
