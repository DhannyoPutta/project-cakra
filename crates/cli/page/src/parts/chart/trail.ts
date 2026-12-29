// The small pictures below a large number: a line without anything beside it, and a bar that
// fills up to a goal.

import { wordsAt } from "./axes.ts";
import { hueOf } from "./colours.ts";
import type { Large, Point } from "./figure.ts";
import type { Written } from "./format.ts";
import { block, ROUND, least, linePath, most, scaleOf } from "./paths.ts";
import { REACH, type Plot } from "./plot.ts";
import { numberWords, rowsOf } from "./words.ts";

const LINE_HIGH = 34;
const BAR_HIGH = 14;
const EMPTY = { right: 0, lines: [], labels: [], newest: () => [] };

export function trailOf({ across, points }: NonNullable<Large["line"]>, name: string, width: number, written: Written = numberWords): Plot | null {
  const there = points.filter((point): point is [number, number] => point[1] !== null);
  if (there.length < 2) return null;
  const values = there.map(([, value]) => value);
  const xOf = scaleOf(points[0]![0], points.at(-1)![0], 3, width - 5);
  const yOf = scaleOf(least(values), most(values), LINE_HIGH - 5, 5);
  const last = there.at(-1)!;
  const nameOf = wordsAt(across, points.map(([at]) => at));
  const colour = hueOf.blue;
  return {
    ...EMPTY, width, height: LINE_HIGH, top: 0, bottom: LINE_HIGH, reach: REACH.line,
    shapes: [
      { is: "line", colour, path: linePath(points as Point[], xOf, yOf) },
      { is: "far", colour, path: `M${xOf(last[0])},${yOf(last[1])}h0` },
    ],
    hits: () => there.map(([at, value], i) => {
      const x = xOf(at);
      const left = i === 0 ? 0 : (xOf(there[i - 1]![0]) + x) / 2;
      const right = i === there.length - 1 ? width : (xOf(there[i + 1]![0]) + x) / 2;
      return {
        area: { x: left, wide: right - left, y: 0, high: LINE_HIGH },
        at: { x, y: yOf(value) },
        chosen: { is: "dot", colour },
        tell: () => ({ head: nameOf(at, true), rows: [{ name, words: written(value) }] }),
      };
    }),
  };
}

export function goalOf(value: number, goal: number, name: string, width: number, written: Written = numberWords): Plot {
  const full = { x: 0, y: 3, wide: width, high: 8 };
  const done = { ...full, wide: width * Math.max(0, Math.min(1, value / goal)) };
  return {
    ...EMPTY, width, height: BAR_HIGH, top: 0, bottom: BAR_HIGH, reach: REACH.dot,
    shapes: [
      { is: "bars", colour: "var(--colours-track)", path: block(full, ROUND.track) },
      ...(done.wide > 0 ? [{ is: "bars", colour: hueOf.blue, path: block(done, ROUND.track) } as const] : []),
    ],
    hits: () => [{
      area: { ...full, y: 0, high: BAR_HIGH },
      at: { x: done.wide, y: 0 },
      chosen: { is: "box", box: done },
      tell: () => ({ head: name, rows: rowsOf({ name: "Reached", value: { count: value, all: goal, of: "goal", is_amount: true } }, written) }),
    }],
  };
}
