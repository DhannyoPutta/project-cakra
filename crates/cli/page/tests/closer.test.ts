import assert from "node:assert/strict";
import { test } from "node:test";
import { closerTo, within, type Part } from "../src/parts/chart/closer.ts";
import type { Axis, Chart, Mark, Point } from "../src/parts/chart/figure.ts";
import { plotOf, type Plot } from "../src/parts/chart/plot.ts";

const number: Axis = { is: "number", name: null, from: null, to: null, is_whole: false };
const chartOf = (across: Axis, ...marks: Mark[]): Chart => ({ across, up: number, series: [{ name: "cups", colour: "blue" }], marks });
const drawn = (chart: Chart): Plot => {
  const plot = plotOf(chart, 300, 150);
  assert(typeof plot !== "string", String(plot));
  return plot;
};
const heads = (chart: Chart) => drawn(chart).hits().map(({ tell }) => tell().head);
/** What shows after dragging between these two shares of the width. */
const dragged = (chart: Chart, from: number, to: number): Chart => {
  const plot = drawn(chart);
  const part = plot.partOf!(plot.right * from, plot.right * to);
  assert(part, "nothing to look at");
  return closerTo(chart, part);
};

const tens: Point[] = Array.from({ length: 11 }, (_, i) => [i, i * i]);
const dots = chartOf(number, { is: "dots", series: 0, points: tens });

test("a drag over points shows those between its ends, and the scale beside them stays", () => {
  const near = dragged(dots, 0.18, 0.62);
  assert.deepEqual(heads(near), ["2", "3", "4", "5", "6"]);
  const beside = (chart: Chart) => drawn(chart).labels.filter(({ x }) => x === 300).map(({ words }) => words);
  assert.deepEqual(beside(near), beside(dots));
  assert.deepEqual(drawn(near).newest(), [{ name: "", value: "5 of 11 points" }]);
  // One just beside the end is not there, also if it would have room.
  assert.deepEqual(heads(closerTo(dots, { from: 1.99, to: 5.99, up: { from: 0, to: 100, ticks: [0, 100] } })), ["2", "3", "4", "5"]);
  // Drawn from the right to the left it is the same.
  assert.deepEqual(heads(dragged(dots, 0.62, 0.18)), ["2", "3", "4", "5", "6"]);
});

test("a drag over nothing, or over everything, changes nothing", () => {
  const { partOf, right } = drawn(dots);
  assert.equal(partOf!(right * 0.62, right * 0.67), null);
  assert.equal(partOf!(-20, 400), null);
  const line = drawn(chartOf(number, { is: "line", series: 0, points: tens, is_dashed: false, is_guide: false }));
  // One value makes no line.
  assert.equal(line.partOf!(line.right * 0.28, line.right * 0.32), null);
});

test("bars of groups stay whole, with their own colours, lines and notes", () => {
  const words: Axis = { is: "words", name: "day", words: ["Mon", "Tue", "Wed", "Thu", "Fri"] };
  const chart: Chart = {
    ...chartOf(words,
      { is: "bars", series: 0, points: [[0, 1], [1, 2], [2, 3], [3, 4], [4, 5]] },
      { is: "zone", is_upright: true, from: 0, to: 2, name: "calm", colour: "grey" },
      { is: "note", at: 2, up: 1, text: "rain" },
      { is: "note", at: 4, up: 1, text: "far" }),
    finish: { tints: new Map([[2, "orange"]]) },
  };
  const near = dragged(chart, 0.25, 0.75);
  assert.deepEqual(heads(near), ["Tue", "Wed", "Thu"]);
  assert.deepEqual(near.marks.slice(1), [
    { is: "zone", is_upright: true, from: 0, to: 1, name: "calm", colour: "grey" }, { is: "note", at: 1, up: 1, text: "rain" },
  ]);
  assert.equal(near.finish!.tints!.get(1), "orange");
  // A part of the part.
  const plot = drawn(near);
  const whole = closerTo(chart, within(chart, part(chart, 0.25, 0.75), plot.partOf!(plot.right * 0.6, plot.right)!));
  assert.deepEqual(heads(whole), ["Thu"]);
});
const part = (chart: Chart, from: number, to: number): Part => {
  const plot = drawn(chart);
  return plot.partOf!(plot.right * from, plot.right * to)!;
};

test("bars beside each other end where one of them ends", () => {
  const bins = Array.from({ length: 5 }, (_, i) => ({ from: i * 2, to: i * 2 + 2, value: i + 1, said: [] }));
  const { from, to } = part(chartOf(number, { is: "bins", series: 0, bins }), 0.25, 0.75);
  assert.deepEqual([from, to], [2, 8]);
});

test("on a scale of tens the ends are where the pointer was", () => {
  const log: Axis = { ...number, is_log: true };
  const { from, to } = part(chartOf(log, { is: "dots", series: 0, points: [[1, 1], [10, 2], [100, 3], [1000, 4], [10000, 5]] }), 0.25, 0.75);
  assert(Math.abs(from - 10) < 1 && Math.abs(to - 1000) < 100, `${from} to ${to}`);
});
