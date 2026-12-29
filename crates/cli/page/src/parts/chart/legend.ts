// Which series of a chart somebody left out with its legend. They are known by their names, because
// after a run there can be others.

import type { Chart } from "./figure.ts";

/** Whether a legend stands above it. One series needs none, and small charts and rings have the
 * names beside them. */
export const hasLegend = ({ series, marks, is_split, is_below, finish }: Chart) =>
  finish?.legend !== "none" && series.length > 1 && !is_split && !is_below && !marks.some(({ is }) => is === "slices" || is === "fit");

/** Two can have the same name. */
const keysOf = ({ series }: Chart) =>
  series.map(({ name }, i) => `${series.slice(0, i).filter((other) => other.name === name).length} ${name}`);

/** The places of those that are left out. Never all, because an empty chart says nothing. */
export function hiddenIn(chart: Chart, left: ReadonlySet<string>): ReadonlySet<number> {
  if (!hasLegend(chart)) return new Set();
  const hidden = new Set(keysOf(chart).flatMap((key, i) => (left.has(key) ? [i] : [])));
  return isAll(chart, hidden) ? new Set() : hidden;
}

const isAll = ({ marks }: Chart, hidden: ReadonlySet<number>) => marks.every((mark) => !("series" in mark) || hidden.has(mark.series));

/** What is left out after a press on one of them. */
export function turned(chart: Chart, left: ReadonlySet<string>, index: number): ReadonlySet<string> {
  const keys = keysOf(chart);
  const hidden = new Set(hiddenIn(chart, left));
  if (!hidden.delete(index)) hidden.add(index);
  if (isAll(chart, hidden)) return left;
  // Those of another run can come back.
  return new Set([...left].filter((key) => !keys.includes(key)).concat([...hidden].map((i) => keys[i]!)));
}
