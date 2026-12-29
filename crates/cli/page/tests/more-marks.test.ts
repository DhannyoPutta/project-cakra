// The marks of the thirteen charts that came later: places over time, parts of a series, groups that
// fit or not, reasons of a model, sounds and hills.

import assert from "node:assert/strict";
import { test } from "node:test";
import type { Axis, Chart, Figure, Mark } from "../src/parts/chart/figure.ts";
import { styled, type Look } from "../src/parts/chart/look.ts";
import { plotOf, type Plot } from "../src/parts/chart/plot.ts";
import { numbersOf } from "../src/parts/saving/numbers.ts";

const NUMBER: Axis = { is: "number", name: null, from: null, to: null, is_whole: false };

const made = (marks: Mark[], more: Partial<Chart> = {}): Chart => ({ across: NUMBER, up: NUMBER, series: [{ name: "One", colour: "blue" }], marks, ...more });
const drawn = (chart: Chart, wide = 330): Plot => {
  const plot = plotOf(chart, wide, 162);
  assert(typeof plot !== "string", String(plot));
  for (const shape of plot.shapes) if ("path" in shape) assert(!/NaN|Infinity|undefined/.test(shape.path), shape.path);
  return plot;
};
const figureOf = (chart: Chart): Figure => ({ about: "", left_out: [], now: [], is: "chart", ...chart });
const looked = (chart: Chart, look: Look): Plot => {
  const done = styled(figureOf(chart), look, false);
  assert(done.is === "chart");
  return drawn(done);
};
const told = (plot: Plot) => plot.hits().map(({ tell }) => {
  const { head, rows } = tell();
  return [head, ...rows.map(({ name, words }) => `${name} ${words}`.trim())].join(", ");
});

test("a point can say more than its two numbers, also where some of them have no place", () => {
  const points = made([{ is: "dots", series: 0, points: [[-1, 2], [3, 4]], said: [[{ name: "cups", value: 2 }], [{ name: "cups", value: 4 }, { name: "Rows", value: { rows: 1 } }]] }]);
  assert.deepEqual(told(drawn(points)), ["One, cups 2", "One, cups 4, Rows 1"]);
  assert.deepEqual(told(looked(points, { across: { scale: "log" } })), ["One, cups 4, Rows 1"]);
  assert.equal(numbersOf(figureOf(points)), "cups,Rows\n2,\n4,1\n");
});
