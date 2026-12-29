// Where things go: places in stages from left to right, and bands between them as wide as their
// amounts.

import { numberAt } from "./closer.ts";
import { cssOf } from "./colours.ts";
import type { Chart, MarkOf, Place } from "./figure.ts";
import { numberFormat } from "./format.ts";
import { cutTo, wideOf as textWide } from "./letters.ts";
import { block, least, most, short, spot } from "./paths.ts";
import { NOTHING, REACH, type Box, type Hit, type Label, type Plot, type Spot } from "./plot.ts";
import { numberWords, rowsOf } from "./words.ts";

/** Unless somebody wants it higher. */
const HEIGHT = 160;
const EDGE = 7;
/** How wide a place is. */
const WIDE = 9;
/** Between two places below each other. Names of very small ones have room then. */
const GAP = 14;
/** With so many places in a stage, the chart gets higher. */
const ROW = 30;
/** Between a place and its name. */
const BESIDE = 7;
/** So high it has to be for its amount below its name. */
const TWO_LINES = 30;
/** What is very little can still be seen. */
const THINNEST = 1;
/** So high is what the pointer has to meet at least. */
const THIN_HIT = 5;

export function sankeyOf({ up, finish = {} }: Chart, { places: all, streams }: MarkOf<"streams">, width: number, usual: number): Plot | string {
  const places = all.filter(({ value }) => value > 0);
  if (up.is !== "words" || places.length === 0 || streams.length === 0) return NOTHING;
  const written = finish.format ? numberFormat(finish.format) : numberWords;
  const nameOf = (at: number) => up.words[at] ?? "";
  const stages = [...Map.groupBy(places.toSorted((a, b) => a.stage - b.stage || a.up - b.up), ({ stage }) => stage).values()];
  const height = Math.max(finish.height === undefined ? HEIGHT : usual, most(stages.map(({ length }) => length)) * ROW);
  /** Pixels for one of the amount. */
  const scale = least(stages.map((own) => scaleOf(own.map(({ value }) => value), height - 2 * EDGE - (own.length - 1) * GAP)));
  const highOf = (value: number) => Math.max(THINNEST, value * scale);
  const step = stages.length > 1 ? (width - WIDE) / (stages.length - 1) : 0;

  const boxes = new Map<number, { place: Place; box: Box; column: number }>();
  stages.forEach((own, column) => {
    let y = EDGE;
    for (const place of own) {
      const high = highOf(place.value);
      boxes.set(place.up, { place, column, box: { x: column * step, y, wide: WIDE, high } });
      y += high + GAP;
    }
  });
  const colourOf = ({ up, colour }: Place) => cssOf(finish.tints?.get(up) ?? colour);

  // On both sides, bands stand in the order of the places that they go to or come from.
  const used = { from: new Map<number, number>(), to: new Map<number, number>() };
  const nextIn = (side: Map<number, number>, at: number, value: number) => {
    const y = side.get(at) ?? boxes.get(at)!.box.y;
    // Not `highOf`: many thin ones would go past the end of their place.
    side.set(at, y + value * scale);
    return y;
  };
  const kept = streams.filter(({ from, to }) => boxes.has(from) && boxes.has(to)).sort((a, b) => a.from - b.from || a.to - b.to);
  const begins = kept.map(({ from, value }) => nextIn(used.from, from, value));
  const bands = kept.map((stream, i) => {
    const [from, to] = [boxes.get(stream.from)!, boxes.get(stream.to)!];
    const high = highOf(stream.value);
    const [begin, end] = [{ x: from.box.x + WIDE, y: begins[i]! }, { x: to.box.x, y: nextIn(used.to, stream.to, stream.value) }];
    return { stream, colour: colourOf(from.place), ...bandOf(begin, end, high) };
  });

  const last = stages.length - 1;
  const isRight = (column: number) => column < last || last === 0;
  /** As wide as the name or the amount below it. */
  const wideOf = ({ up, value }: Place) => Math.max(textWide(nameOf(up)), highOf(value) > TWO_LINES ? textWide(written(value)) : 0);
  const labels = [...boxes.values()].flatMap(({ place, box, column }): Label[] => {
    const middle = box.y + box.high / 2;
    // Between the last two stages there are names from both sides, and some are at the same height.
    const others = column < last - 1 ? [] : [...boxes.values()]
      .filter((other) => other.column === (column === last ? last - 1 : last) && Math.abs(other.box.y + other.box.high / 2 - middle) < 2 * GAP)
      .map(({ place }) => wideOf(place));
    const gap = (last === 0 ? width : step) - WIDE - 2 * BESIDE;
    const room = others.length === 0 ? gap : Math.max((gap - BESIDE) / 2, gap - BESIDE - most(others));
    const own = isRight(column) ? { x: box.x + WIDE + BESIDE, anchor: "start" as const } : { x: box.x - BESIDE, anchor: "end" as const };
    const name = { ...own, words: cutTo(nameOf(place.up), room), isClear: true, isOver: true };
    if (box.high <= TWO_LINES) return [{ ...name, y: middle + 4.5 }];
    return [{ ...name, y: middle - 3 }, { ...own, y: middle + 12, words: written(place.value), isClear: true, isOver: true }];
  });

  const placeHit = ({ place, box }: { place: Place; box: Box }): Hit => ({
    area: box, at: { x: box.x + WIDE / 2, y: box.y + Math.min(box.high / 2, 40) }, chosen: { is: "box", box },
    tell: () => ({ head: nameOf(place.up), rows: place.said.flatMap((said) => rowsOf(said, written)) }),
  });
  return {
    width, height, right: width, top: 0, bottom: height, lines: [], labels, reach: REACH.dot, newest: () => [],
    shapes: [
      ...bands.map(({ path, colour }) => ({ is: "streams", path, colour } as const)),
      ...[...boxes.values()].map(({ place, box }) => ({ is: "bars", colour: colourOf(place), path: block(box) } as const)),
    ],
    // Each place, and what goes on from it.
    hits: () => [...boxes.values()].flatMap((one) => [placeHit(one), ...bands.filter(({ stream }) => stream.from === one.place.up).map(({ stream, path, area, isIn }): Hit => ({
      area, isIn, chosen: { is: "path", path },
      at: { x: area.x + area.wide / 2, y: area.y + area.high / 2 },
      tell: () => ({ head: `${nameOf(stream.from)} to ${nameOf(stream.to)}`, rows: stream.said.flatMap((said) => rowsOf(said, written)) }),
    }))]),
  };
}

/** Pixels for one of the amount, so that all of them fit into `room`, also those that are drawn
 * higher than they are. */
function scaleOf(values: number[], room: number): number {
  let [rest, left] = [values.toSorted((a, b) => a - b), room];
  for (;;) {
    const scale = left / rest.reduce((sum, value) => sum + value, 0);
    if (rest.length === 1 || rest[0]! * scale >= THINNEST) return scale;
    [rest, left] = [rest.slice(1), left - THINNEST];
  }
}

/** A band that leaves and arrives level, and whether a point is on it. */
function bandOf(from: Spot, to: Spot, high: number) {
  const middle = (from.x + to.x) / 2;
  const curve = (y: number, end: number) => `C${spot(middle, y)} ${spot(middle, end)} ${spot(to.x, end)}`;
  const path = `M${spot(from.x, from.y)}${curve(from.y, to.y)}V${short(to.y + high)}C${spot(middle, to.y + high)} ${spot(middle, from.y + high)} ${spot(from.x, from.y + high)}Z`;
  const area: Box = { x: from.x, wide: to.x - from.x, y: Math.min(from.y, to.y), high: Math.abs(to.y - from.y) + high };
  // Where the curve is, from 0 to 1 on its way: a curve of Bézier with these four points.
  const xOf = (at: number) => from.x + (to.x - from.x) * at * (1.5 - 1.5 * at + at * at);
  const yOf = (at: number) => from.y + (to.y - from.y) * at * at * (3 - 2 * at);
  const isIn = (x: number, y: number) => {
    const upper = yOf(numberAt(xOf, x, 0, 1));
    // A thin one is easy to hit too.
    const beside = Math.max(0, (THIN_HIT - high) / 2);
    return y >= upper - beside && y <= upper + high + beside;
  };
  return { path, area, isIn };
}
