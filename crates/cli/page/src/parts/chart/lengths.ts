// Lying bars: a name on the left, a bar for each series or a line with a dot, and its number behind it.

import { cssOf } from "./colours.ts";
import type { Chart, Length } from "./figure.ts";
import { numberFormat } from "./format.ts";
import { block, cut, scaleOf, short, spot } from "./paths.ts";
import { LETTER, NOTHING, REACH, type Box, type Label, type Plot, type Shape } from "./plot.ts";
import { round } from "./signs.ts";
import { numberWords, rowsOf } from "./words.ts";

/** Above the first one. */
const TOP = 6;
/** From one row to the next. Many get less room. */
export const rowOf = (rows: number) => (rows <= 12 ? 27 : 20);
/** The same for bars of several series below each other: how high each is, the room to the next one,
 * and that to the next row. */
const SEVERAL = { thick: 11, room: 2, between: 12 };
/** Half as wide as a dot. */
export const DOT = 5;
/** Between two dots, or from nothing to one. */
export const THIN = "var(--colours-tagEdge)";
/** For the names on the left. */
export const roomFor = (words: string[], width: number) =>
  Math.min(width * 0.4, Math.max(48, Math.max(...words.map((word) => word.length)) * LETTER + 14));

export function lengthsOf({ across, up, series, marks, finish = {} }: Chart, width: number): Plot | string {
  const bars = marks.filter((mark) => mark.is === "lengths" || mark.is === "drops");
  const isDots = bars.some(({ is }) => is === "drops");
  /** With its place among those of the same row. */
  const all = bars.flatMap((mark, own) => mark.lengths.map((one) => ({ ...one, own, series: mark.series })));
  if (up.is !== "words" || all.length === 0) return NOTHING;
  const reaches = marks.flatMap((mark) => (mark.is === "reaches" ? mark.reaches : []));
  const written = finish.format ? numberFormat(finish.format) : numberWords;
  const colourOf = (one: Length & { series: number }) => cssOf(finish.tints?.get(one.up) ?? series[one.series]!.colour);
  const isAlone = bars.length === 1;
  const step = isAlone ? 0 : SEVERAL.thick + SEVERAL.room;
  const row = isAlone ? rowOf(up.words.length) : bars.length * step - SEVERAL.room + SEVERAL.between;
  const thick = isAlone ? Math.round(row * 0.67) : SEVERAL.thick;
  const values = all.map(({ value }) => value);
  const left = roomFor(up.words, width);
  const behind = Math.max(...values.map((value) => written(value).length)) * LETTER + 10 + (isDots ? DOT : 0);
  const ends = [0, ...values, ...reaches.flatMap(({ from, to }) => [from, to]), ...(across.is === "number" ? [across.from ?? 0, across.to ?? 0] : [])];
  const [low, high] = [Math.min(...ends), Math.max(...ends)];
  const xOf = scaleOf(low, high, left, Math.max(left + 20, width - behind));
  const middleOf = (at: number) => TOP + (at + 0.5) * row;
  const boxOf = ({ up, value, own }: { up: number; value: number; own: number }): Box => {
    const [from, to] = low === high ? [left, left] : [xOf(0), xOf(value)];
    const y = middleOf(up) - ((bars.length - 1) * step + thick) / 2 + own * step;
    return { x: Math.min(from, to), wide: Math.abs(to - from), y, high: thick };
  };
  const dotOf = (one: { up: number; value: number }) => ({ x: low === high ? left : xOf(one.value), y: middleOf(one.up) });
  const labels = [
    ...[...new Set(all.map(({ up }) => up))].map((at): Label => (
      { x: 0, y: middleOf(at) + 4.5, words: cut(up.words[at] ?? "", Math.floor((left - 8) / LETTER)), anchor: "start" })),
    ...all.map((one): Label => {
      const box = boxOf(one);
      const end = Math.max(box.x + box.wide, ...reaches.filter(({ up }) => up === one.up).map(({ to }) => xOf(to)));
      return { x: end + (isDots ? DOT : 0) + 6, y: box.y + box.high / 2 + 4.5, words: written(one.value), anchor: "start", isClear: one.own === 0 };
    }),
  ];
  const height = TOP + up.words.length * row;
  const shapes: Shape[] = [...Map.groupBy(all, colourOf)].map(([colour, own]) => ({ is: "bars", colour, path: own.map((one) => (isDots ? round(DOT)(dotOf(one)) : block(boxOf(one)))).join("") }));
  if (isDots) shapes.unshift({ is: "whiskers", colour: THIN, path: all.map((one) => `M${spot(low === high ? left : xOf(0), middleOf(one.up))}H${short(dotOf(one).x)}`).join("") });
  if (reaches.length > 0) {
    shapes.push({ is: "reaches", colour: "", path: reaches.map(({ up, from, to }) => `M${short(xOf(from))},${short(middleOf(up))}H${short(xOf(to))}`).join("") });
  }
  return {
    width, height, right: width, top: 0, bottom: height, lines: [], labels, reach: REACH.dot, shapes,
    hits: () => all.toSorted((a, b) => a.up - b.up || a.own - b.own).map((one) => {
      const box = boxOf(one);
      const high = row / bars.length;
      return {
        area: { x: 0, wide: width, y: TOP + one.up * row + one.own * high, high },
        at: isDots ? dotOf(one) : { x: box.x + box.wide / 2, y: box.y },
        chosen: isDots ? { is: "path", path: round(DOT)(dotOf(one)) } : { is: "box", box },
        tell: () => ({ head: up.words[one.up] ?? "", rows: one.said.flatMap((said) => rowsOf(said, written)) }),
      };
    }),
    newest: () => [],
  };
}
