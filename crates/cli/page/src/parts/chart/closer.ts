// Only a part of a chart, from left to right, to look at it more closely. Nothing is counted again:
// it is what the page has already.

import type { Chart, Mark } from "./figure.ts";
import { movedMark } from "./look.ts";

export type Part = {
  /** Numbers of the axis, or the places of the first and the last word. */
  from: number;
  to: number;
  /** The scale that goes up stays as it is, so that one sees what became larger. */
  up: { from: number; to: number; ticks: number[] };
};

/** The chart between the two ends of the part. */
export function closerTo<C extends Chart>(chart: C, { from, to, up }: Part): C {
  const own = chart.up.is === "number" ? { ...chart.up, ...up } : chart.up;
  if (chart.across.is !== "words") return { ...chart, up: own, across: { ...chart.across, from, to } };
  const places = chart.across.words.map((_, i) => i).slice(from, to + 1);
  const marks = chart.marks.flatMap((mark): Mark[] => {
    if (mark.is === "note") return mark.at < from || mark.at > to ? [] : [{ ...mark, at: mark.at - from }];
    if (mark.is !== "zone" || !mark.is_upright) return movedMark(mark, places, null);
    const [low, high] = [mark.from ?? from, mark.to ?? to];
    return high < from || low > to ? [] : [{ ...mark, from: Math.max(low, from) - from, to: Math.min(high, to) - from }];
  });
  const tints = chart.finish?.tints && new Map([...chart.finish.tints].map(([at, paint]) => [at - from, paint]));
  return { ...chart, up: own, across: { ...chart.across, words: chart.across.words.slice(from, to + 1) }, marks, ...(tints && { finish: { ...chart.finish, tints } }) };
}

/** A part of a part, in the numbers of the whole. */
export const within = (chart: Chart, outer: Part | null, inner: Part): Part =>
  outer === null || chart.across.is !== "words" ? inner : { ...inner, from: outer.from + inner.from, to: outer.from + inner.to };

/** Which number stands at a place, for any scale that only goes up. */
export function numberAt(xOf: (at: number) => number, x: number, from: number, to: number): number {
  let [low, high] = [from, to];
  for (let i = 0; i < 60; i += 1) {
    const middle = low + (high - low) / 2;
    if (xOf(middle) < x) low = middle;
    else high = middle;
  }
  return high;
}
