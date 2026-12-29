// A line for each group through its places, the first one on top, with the names where they end.

import { acrossOf, belowOf, wordsAt } from "./axes.ts";
import { cssOf } from "./colours.ts";
import type { Chart, MarkOf } from "./figure.ts";
import { numberFormat, type Written } from "./format.ts";
import { cutTo, widestOf } from "./letters.ts";
import { most, spot } from "./paths.ts";
import { NOTHING, REACH, type Hit, type Label, type Plot, type Shape } from "./plot.ts";
import { round } from "./signs.ts";
import { numberWords, rowsOf } from "./words.ts";

const TOP = 12;
/** From one place to the next. Many get less room. */
const rowOf = (places: number) => (places <= 8 ? 26 : 20);
const BELOW = 32;
/** Between the last dot and the names. */
const BESIDE = 12;
/** What one looks for, and all others. */
const STRONG = { thick: 2.6, dot: 4.6 };
const CALM = { thick: 1.8, dot: 3.6 };
/** Closer to each other, dots would be a thick line. */
const NEAR = 12;

export function ranksOf({ across, up, series, marks, finish = {} }: Chart, width: number): Plot | string {
  const ends = across.is === "words" ? { from: null, to: null } : across;
  const isIn = (at: number) => at >= (ends.from ?? -Infinity) && at <= (ends.to ?? Infinity);
  const lines = marks.filter((mark): mark is MarkOf<"ranks"> => mark.is === "ranks").flatMap((mark) => mark.ranks.map((line) => {
    const kept = line.points.map((point, i) => ({ point, said: line.said[i]! })).filter(({ point: [at] }) => isIn(at));
    const colour = cssOf(finish.tints?.get(line.up) ?? series[mark.series]!.colour);
    return { up: line.up, series: mark.series, colour, points: kept, ...(series[mark.series]!.colour === "grey" ? CALM : STRONG) };
  })).filter(({ points }) => points.length > 0);
  if (up.is !== "words" || lines.length === 0) return NOTHING;
  const written: Written = finish.format ? numberFormat(finish.format) : numberWords;
  const ats = [...new Set(lines.flatMap(({ points }) => points.map(({ point: [at] }) => at)))].sort((a, b) => a - b);
  const last = most(lines.flatMap(({ points }) => points.map(({ point: [, place] }) => place)));
  const step = rowOf(last);
  const yOf = (place: number) => TOP + (place - 1) * step;
  const left = widestOf([String(last)]) + BESIDE;
  const atEnd = lines.filter(({ points }) => points.at(-1)!.point[0] === ats.at(-1));
  const names = Math.min(width * 0.4, widestOf(atEnd.map(({ up: own }) => up.words[own] ?? "")));
  const room = width - left - names - BESIDE;
  const { xOf: inside, slot, from, to } = acrossOf(across, ats, room, [], 1, [], STRONG.dot);
  // The first and the last word need no room beside them, because the lines end there.
  const isWords = across.is === "words" && ats.length > 1;
  const xOf = (at: number) => left + (isWords ? STRONG.dot + ((at - ats[0]!) / (ats.at(-1)! - ats[0]!)) * (room - 2 * STRONG.dot) : inside(at));
  const gap = ats.length > 1 ? Math.min(...ats.slice(1).map((at, i) => xOf(at) - xOf(ats[i]!))) : room;
  const bottom = yOf(last) + STRONG.dot;
  const placeOf = wordsAt(across, ats);
  const pathOf = ({ points }: (typeof lines)[number]) => points.map(({ point: [at, place] }, i) => {
    const [x, y] = [xOf(at), yOf(place)];
    const before = points[i - 1]?.point;
    // Somewhere between, it had no place.
    if (!before || ats.indexOf(at) - ats.indexOf(before[0]) > 1) return `M${spot(x, y)}`;
    const middle = (xOf(before[0]) + x) / 2;
    return `C${spot(middle, yOf(before[1]))} ${spot(middle, y)} ${spot(x, y)}`;
  }).join("");
  const below = isWords
    ? belowOf({ ...across, words: ats.map((at) => across.words[at] ?? "") }, ats, { from, to, slot: gap, right: width - left, y: bottom + BELOW - 14 }, (i) => xOf(ats[i]!) - left, placeOf)
    : belowOf(across, ats, { from, to, slot, right: room, y: bottom + BELOW - 14 }, (at) => xOf(at) - left, placeOf);
  return {
    width, height: bottom + BELOW - 10, right: width, top: 0, bottom, lines: [], reach: REACH.dot,
    ...(finish.opacity !== undefined && { opacity: finish.opacity }),
    // What one looks for lies above the others.
    shapes: lines.toSorted((one, other) => other.series - one.series).flatMap((line): Shape[] => [
      { is: "line", colour: line.colour, thick: line.thick, path: pathOf(line) },
      ...(gap < NEAR ? [] : [{ is: "signs", colour: line.colour, path: line.points.map(({ point: [at, place] }) => round(line.dot)({ x: xOf(at), y: yOf(place) })).join("") } as const]),
    ]),
    labels: [
      ...Array.from({ length: last }, (_, i): Label => ({ x: 0, y: yOf(i + 1) + 4.5, words: String(i + 1), anchor: "start" })),
      ...atEnd.map((line): Label => ({
        x: width - names, y: yOf(line.points.at(-1)!.point[1]) + 4.5, words: cutTo(up.words[line.up] ?? "", names + 1), anchor: "start", isClear: line.thick === STRONG.thick,
      })),
      ...below.map((label) => ({ ...label, x: label.x + left })),
    ],
    hits: () => lines.toSorted((one, other) => one.up - other.up).flatMap(({ up: own, colour, points }) => points.map(({ point: [at, place], said }): Hit => ({
      area: null,
      at: { x: xOf(at), y: yOf(place) },
      chosen: { is: "dot", colour },
      tell: () => ({
        head: up.words[own] ?? "",
        rows: [{ name: across.is === "words" ? "" : across.name ?? "", words: placeOf(at, true) }, ...said.flatMap((one) => rowsOf(one, written))],
      }),
    }))),
    newest: () => [],
  };
}
