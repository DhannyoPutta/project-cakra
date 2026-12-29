// A ring with the share of each group, and their names beside it.

import { cssOf } from "./colours.ts";
import type { Chart, MarkOf } from "./figure.ts";
import { numberFormat } from "./format.ts";
import { APART, cutTo, wideOf, widestOf } from "./letters.ts";
import { spot } from "./paths.ts";
import { NOTHING, REACH, type Box, type Label, type Plot, type Shape, type Spot } from "./plot.ts";
import { round } from "./signs.ts";
import { numberWords, rowsOf, shortPercentWords, write } from "./words.ts";

/** Lower than most charts, unless somebody wants it higher. */
const HEIGHT = 152;
const EDGE = 13;
/** Of its half, how thick the ring is. */
const THICK = 0.35;
/** Between two parts, as an angle. */
const GAP = 0.02;
const ROW = 28;
const SMALLEST = 46;
/** All that is neither ring nor name: its edge, the dots, the shares and what is between them. */
const BESIDE = 17 + 32 + 12 + 34 + 18;
const FULL = 2 * Math.PI;

export function ringOf({ series, finish = {} }: Chart, { slices, all, name }: MarkOf<"slices">, width: number, usual: number): Plot | string {
  if (slices.length === 0 || all <= 0) return NOTHING;
  const written = finish.format ? numberFormat(finish.format) : numberWords;
  const height = Math.max(finish.height === undefined ? HEIGHT : usual, slices.length * ROW);
  // Smaller if the names need the room, but not so small that nobody can compare the parts.
  const names = widestOf(slices.map((slice) => series[slice.series]?.name ?? ""));
  const outer = Math.min(height / 2 - EDGE, width * 0.2, Math.max(SMALLEST, (width - names - BESIDE) / 2));
  const inner = outer * (1 - THICK);
  const middle = { x: outer + 17, y: height / 2 };
  const left = middle.x + outer + Math.min(47, width * 0.1);

  let end = -FULL / 4;
  const parts = slices.map((slice, i) => {
    const from = end;
    end += (slice.value / all) * FULL;
    const row: Box = { x: left - 8, wide: width - left + 8, y: middle.y + (i - slices.length / 2) * ROW, high: ROW };
    return { slice, from, to: end, row, colour: cssOf(series[slice.series]?.colour ?? "grey"), name: series[slice.series]?.name ?? "" };
  });
  const pathOf = ({ from, to }: { from: number; to: number }) => {
    const gap = slices.length > 1 ? Math.min(GAP, (to - from) / 4) : 0;
    return sector(middle, outer, inner, from + gap, to - gap);
  };
  const total = written(all);
  // In the middle there is room for a few letters.
  const room = inner * 1.7;
  const short = wideOf(total) > room ? write(all, { notation: "compact", maximumFractionDigits: 1 }) : total;
  const labels = parts.flatMap(({ slice, row, name }): Label[] => {
    const share = shortPercentWords((slice.value / all) * 100);
    const y = row.y + ROW / 2 + 4.5;
    return [
      { x: left + 12, y, words: cutTo(name, width - left - 18 - wideOf(share) - APART), anchor: "start" },
      { x: width - 6, y, words: share, anchor: "end", isClear: true },
    ];
  });
  return {
    width, height, right: width, top: 0, bottom: height, lines: [], reach: REACH.dot, newest: () => [],
    labels: [
      { x: middle.x, y: middle.y - 2, words: short, anchor: "middle", ink: "var(--colours-text)" },
      { x: middle.x, y: middle.y + 14, words: cutTo(name, room), anchor: "middle" },
      ...labels,
    ],
    shapes: parts.map((one): Shape => ({ is: "bars", colour: one.colour, path: pathOf(one) + round(5)({ x: left, y: one.row.y + ROW / 2 }) })),
    hits: () => parts.map((one) => {
      const at = (one.from + one.to) / 2;
      return {
        area: { x: 0, y: 0, wide: width, high: height },
        isIn: (x, y) => {
          if (x >= one.row.x) return y >= one.row.y && y < one.row.y + ROW;
          const far = Math.hypot(x - middle.x, y - middle.y);
          const angle = Math.atan2(y - middle.y, x - middle.x);
          // The first one begins at the top.
          const turned = angle < -FULL / 4 ? angle + FULL : angle;
          return far >= inner - 1 && far <= outer + 1 && turned >= one.from && turned <= one.to;
        },
        at: { x: middle.x + outer * Math.cos(at), y: middle.y + outer * Math.sin(at) },
        chosen: { is: "path", path: pathOf(one) },
        tell: () => ({ head: one.name, rows: one.slice.said.flatMap((said) => rowsOf(said, written)) }),
      };
    }),
  };
}

/** A part of a ring, from one angle to another one. */
function sector(middle: Spot, outer: number, inner: number, from: number, to: number): string {
  const at = (r: number, angle: number) => spot(middle.x + r * Math.cos(angle), middle.y + r * Math.sin(angle));
  // An arc cannot end where it begins, so a whole ring has two halves.
  if (to - from > FULL - 1e-6) return sector(middle, outer, inner, from, from + FULL / 2) + sector(middle, outer, inner, from + FULL / 2, from + FULL - 1e-6 * 2);
  const isLarge = to - from > FULL / 2 ? 1 : 0;
  return `M${at(outer, from)}A${outer},${outer} 0 ${isLarge} 1 ${at(outer, to)}L${at(inner, to)}A${inner},${inner} 0 ${isLarge} 0 ${at(inner, from)}Z`;
}
