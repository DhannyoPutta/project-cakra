// Where everything of a chart is, in pixels. Knows nothing of the page.

import type { Way } from "./views.ts";

type At = number | string;

/** One layer, as the server read it (`crates/engine/src/duck/draw.rs`). */
export type Drawn = {
  across: "day" | "time" | "number" | "word";
  points: [At, (number | null)[]][];
  all_rows: number;
  is_part: boolean;
};

export type Series = { way: Way; name: string; colour: string; drawn: Drawn };

type Spot = { x: number; y: number };
export type Mark =
  | { is: "line"; path: string; colour: string }
  | { is: "points"; path: string; colour: string }
  | { is: "area"; path: string; colour: string }
  | { is: "bars"; path: string; colour: string };

/** One place from left to right, and what every series has there. */
export type Place = {
  x: number;
  words: string;
  values: { name: string; colour: string; words: string; spots: Spot[] }[];
};

export type Plot = {
  width: number;
  height: number;
  /** Where the lines across end, and the numbers begin. */
  right: number;
  bottom: number;
  ticks: { y: number; words: string }[];
  marks: Mark[];
  places: Place[];
  below: { x: number; words: string; anchor: "start" | "middle" | "end" }[];
};

const LEFT = 4;
const TOP = 8;
/** For the words below. */
const BELOW = 22;
/** About as wide as a letter of the small words. */
const LETTER = 6.6;
const WIDEST_BAR = 24;

/** All of a chart, or why there is none. */
export function plotOf(series: Series[], width: number, height: number): Plot | string {
  const kinds = new Set(series.map(({ drawn }) => (drawn.across === "day" ? "time" : drawn.across)));
  if (kinds.size > 1) {
    return "These do not fit into one chart, because one has dates or numbers from left to right, and another one has something else.";
  }
  const isWords = kinds.has("word");
  const ats = isWords
    ? inOrder(series.map(({ drawn }) => drawn.points.map(([at]) => at)))
    : [...new Set(series.flatMap(({ drawn }) => drawn.points.map(([at]) => at as number)))].sort((a, b) => a - b);
  const numbers = series.flatMap(({ drawn }) => drawn.points.flatMap(([, all]) => all)).filter((one) => one !== null);
  if (numbers.length === 0) return "There is nothing to draw yet, because no row has a number.";
  const bars = series.filter(({ way }) => way === "bars");
  // A bar says how much by how long it is, so it begins at nothing.
  const all = bars.length > 0 ? [...numbers, 0] : numbers;
  const heights = ticksOf(least(all), most(all));
  const words = tickWords(heights);
  const right = width - Math.max(34, ...words.map((word) => word.length * LETTER + 8));
  const bottom = height - BELOW;
  const [low, high] = [heights[0]!, heights.at(-1)!];
  // Halves, because the whole way can be more than a number can be.
  const yOf = (value: number) => TOP + ((high / 2 - value / 2) / (high / 2 - low / 2)) * (bottom - TOP);

  const room = right - LEFT;
  const { xOf, slot } = acrossOf(ats, isWords, room, bars);
  const thick = Math.max(1, Math.min(WIDEST_BAR, (slot * 0.62) / Math.max(1, bars.length)));

  const isDay = series.every(({ drawn }) => drawn.across === "day");
  const wordsOf = (at: At) => (typeof at === "string" ? at : kinds.has("time") ? timeWords(at, isDay) : plain(at));
  const known = series.map(({ drawn }) => Map.groupBy(drawn.points, ([at]) => at));
  const places = ats.map((at): Place => ({
    x: xOf(at),
    words: wordsOf(at),
    values: series.flatMap(({ way, name, colour }, i) => {
      const own = known[i]!.get(at)?.map(([, all]) => all);
      if (!own) return [];
      return [{
        name,
        colour,
        words: valueWords(own, way === "band"),
        spots: way === "bars" ? [] : own.flat().flatMap((one) => (one === null ? [] : [{ x: xOf(at), y: yOf(one) }])),
      }];
    }),
  }));

  // Behind everything the wide ones, and on top what is thin.
  const order: Way[] = ["band", "bars", "line", "points"];
  const marks = order.flatMap((way) => series.filter((one) => one.way === way)).map(({ way, colour, drawn }): Mark => {
    const spots = drawn.points.map(([at, all]) => ({ x: xOf(at), all }));
    // Two layers can have the same words in another order.
    if (isWords) spots.sort((a, b) => a.x - b.x);
    const p = (x: number, value: number) => `${short(x)},${short(yOf(value))}`;
    if (way === "band") {
      const parts = runsOf(spots, ({ all }) => all[0] !== null && all[1] !== null);
      const path = parts.map((part) => {
        const lower = part.map(({ x, all }) => p(x, all[0]!));
        const upper = part.toReversed().map(({ x, all }) => p(x, all[1]!));
        return `M${[...lower, ...upper].join("L")}Z`;
      });
      return { is: "area", colour, path: path.join("") };
    }
    const there = ({ all }: { all: (number | null)[] }) => all[0] !== null;
    if (way === "line") {
      // One alone is a dot, because the ends of the line are round.
      const path = runsOf(spots, there).map((part) =>
        part.length === 1 ? `M${p(part[0]!.x, part[0]!.all[0]!)}h0` : `M${part.map(({ x, all }) => p(x, all[0]!)).join("L")}`,
      );
      return { is: "line", colour, path: path.join("") };
    }
    if (way === "points") {
      return { is: "points", colour, path: spots.filter(there).map(({ x, all }) => `M${p(x, all[0]!)}h0`).join("") };
    }
    const own = bars.findIndex((one) => one.drawn === drawn);
    const path = spots.filter(there).map(({ x, all }) => {
      const left = x + (own - bars.length / 2) * thick;
      const zero = yOf(0);
      return `M${short(left)},${short(zero)}V${short(yOf(all[0]!))}h${short(bars.length > 1 ? Math.max(1, thick - 1) : thick)}V${short(zero)}Z`;
    });
    return { is: "bars", colour, path: path.join("") };
  });

  return {
    width, height, right, bottom,
    ticks: heights.map((height, i) => ({ y: yOf(height), words: words[i]! })),
    marks,
    places,
    below: belowOf(places, isWords, slot, right),
  };
}

/** All words once, in an order that fits to that of every layer, if there is one. */
function inOrder(layers: At[][]): At[] {
  const all: At[] = [];
  for (const layer of layers) {
    const known = new Set(all);
    let waiting: At[] = [];
    for (const word of new Set(layer)) {
      if (!known.has(word)) waiting.push(word);
      else {
        all.splice(all.indexOf(word), 0, ...waiting);
        waiting = [];
      }
    }
    all.push(...waiting);
  }
  return all;
}

/** What one layer has at one place. */
function valueWords(all: (number | null)[][], isBand: boolean): string {
  const words = (one: number | null) => (one === null ? "empty" : numberWords(one));
  if (all.length <= 3) return all.map((one) => one.map(words).join(isBand ? " to " : "")).join(", ");
  const numbers = all.flat().filter((one) => one !== null);
  if (numbers.length === 0) return "empty";
  return `${all.length.toLocaleString("en")} values from ${words(least(numbers))} to ${words(most(numbers))}`;
}

function acrossOf(ats: At[], isWords: boolean, room: number, bars: Series[]) {
  if (isWords) {
    const slot = room / Math.max(1, ats.length);
    const place = new Map(ats.map((at, i) => [at, LEFT + (i + 0.5) * slot]));
    return { slot, xOf: (at: At) => place.get(at)! };
  }
  // Halves, because the whole way can be more than a number can be.
  const [first, last] = [(ats[0] as number) / 2, (ats.at(-1) as number) / 2];
  if (first === last) return { slot: room, xOf: () => LEFT + room / 2 };
  // Only between bars, because a line next to them can have many more places.
  const own = [...new Set(bars.flatMap(({ drawn }) => drawn.points.map(([at]) => (at as number) / 2)))].sort((a, b) => a - b);
  let gap = last - first;
  for (let i = 1; i < own.length; i += 1) gap = Math.min(gap, own[i]! - own[i - 1]!);
  // Room for half of the bars on each side.
  const share = gap / (last - first);
  const side = bars.length > 0 ? Math.min((room * share) / (1 + share) / 2, (WIDEST_BAR * bars.length) / 2) : 0;
  const inner = room - 2 * side;
  return { slot: inner * share, xOf: (at: At) => LEFT + side + (((at as number) / 2 - first) / (last - first)) * inner };
}

/** The parts of a list without gaps. */
function runsOf<T>(all: T[], isThere: (one: T) => boolean): T[][] {
  const runs: T[][] = [[]];
  for (const one of all) {
    if (isThere(one)) runs.at(-1)!.push(one);
    else if (runs.at(-1)!.length > 0) runs.push([]);
  }
  return runs.filter((run) => run.length > 0);
}

/** The first and the last, or each of a few words. */
function belowOf(places: Place[], isWords: boolean, slot: number, right: number): Plot["below"] {
  const [first, last] = [places[0]!, places.at(-1)!];
  if (isWords && places.every(({ words }) => words.length * LETTER < slot - 4)) {
    return places.map(({ x, words }) => ({ x, words, anchor: "middle" }));
  }
  if (first === last) return [{ x: first.x, words: first.words, anchor: "middle" }];
  const most = Math.floor((right - LEFT) / 2 / LETTER) - 1;
  return [
    { x: LEFT, words: cut(first.words, most), anchor: "start" },
    { x: right, words: cut(last.words, most), anchor: "end" },
  ];
}

const cut = (words: string, most: number) => (words.length > most ? `${words.slice(0, Math.max(1, most - 1))}…` : words);
const least = (all: number[]) => all.reduce((a, b) => Math.min(a, b));
const most = (all: number[]) => all.reduce((a, b) => Math.max(a, b));
const short = (pixels: number) => Number(pixels.toFixed(1));

/** Three or four round numbers around these two. */
export function ticksOf(low: number, high: number): number[] {
  // Also if only the last digits differ, as with 0.3 and 0.1 + 0.2.
  if (high - low <= Math.max(Math.abs(low), Math.abs(high)) * 1e-10) {
    if (low === 0) return [0, 1];
    [low, high] = low > 0 ? [0, high] : [low, 0];
  }
  const span = high - low;
  if (!Number.isFinite(span) || span < 1e-300) return [low, high];
  const power = 10 ** Math.floor(Math.log10(span / 3));
  for (const unit of [1, 2, 2.5, 5, 10, 20].map((one) => one * power)) {
    // Not one more because of the last digit of a fraction.
    const from = Math.floor(low / unit + 1e-9);
    const to = Math.ceil(high / unit - 1e-9);
    if (to - from <= 3) return Array.from({ length: to - from + 1 }, (_, i) => Number(((from + i) * unit).toPrecision(14)));
  }
  return [low, high];
}

/** All in the same way, with as many digits as it takes to tell them apart. */
function tickWords(ticks: number[]): string[] {
  const large = Math.max(...ticks.map(Math.abs));
  const isFar = large >= 1e15 || large < 1e-4;
  const words = (digits: number) => ticks.map((tick) => {
    if (isFar) return tick === 0 ? "0" : tick.toExponential(digits - 1);
    return tick.toLocaleString("en", large >= 10_000
      ? { notation: "compact", maximumFractionDigits: digits }
      : { maximumFractionDigits: digits + 4 });
  });
  let digits = 2;
  while (digits < 16 && new Set(words(digits)).size < ticks.length) digits += 1;
  return words(digits);
}

/** A number that somebody reads. */
export function numberWords(value: number): string {
  const size = Math.abs(value);
  if (value !== 0 && (size >= 1e15 || size < 1e-6)) return value.toExponential(2);
  return value.toLocaleString("en", size < 1 ? { maximumSignificantDigits: 3 } : { maximumFractionDigits: 2 });
}

/** One from left to right can be a year, so it has no commas. */
const plain = (value: number) =>
  Math.abs(value) >= 1e15 ? value.toExponential(2) : value.toLocaleString("en", { useGrouping: false, maximumFractionDigits: 6 });

function timeWords(time: number, isDay: boolean): string {
  // Farther away than a browser can say.
  if (Math.abs(time) > 8.64e15) return plain(time);
  const [day, clock] = new Date(time).toISOString().split("T") as [string, string];
  if (isDay) return day;
  return `${day} ${clock.slice(0, clock.startsWith(":00", 5) ? 5 : 8)}`;
}

/** The place that is next to the pointer. */
export function nearest(places: Place[], x: number): number {
  let best = 0;
  places.forEach((place, i) => {
    if (Math.abs(place.x - x) < Math.abs(places[best]!.x - x)) best = i;
  });
  return best;
}
