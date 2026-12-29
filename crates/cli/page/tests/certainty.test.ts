// The charts about how sure something is, and the one about where things go.

import assert from "node:assert/strict";
import { test } from "node:test";
import { closerTo } from "../src/parts/chart/closer.ts";
import type { Axis, Chart, Figure, Mark, Said, Spread } from "../src/parts/chart/figure.ts";
import { styled, type Look } from "../src/parts/chart/look.ts";
import { plotOf, type Plot } from "../src/parts/chart/plot.ts";
import { numbersOf } from "../src/parts/saving/numbers.ts";

const words = (...all: string[]): Axis => ({ is: "words", name: null, words: all });
const NUMBER: Axis = { is: "number", name: null, from: null, to: null, is_whole: false };
const said = (name: string, value: Said["value"]): Said => ({ name, value });
const figureOf = (chart: Partial<Chart>, ...marks: Mark[]): Figure & Chart => ({
  is: "chart", about: "", left_out: [], now: [], across: NUMBER, up: NUMBER, series: [{ name: "cups", colour: "blue" }], marks, ...chart,
});
const drawn = (chart: Chart, width = 300, height = 160): Plot => {
  const plot = plotOf(chart, width, height);
  assert(typeof plot !== "string", String(plot));
  return plot;
};
const looked = (figure: Figure, look: Look): Figure & Chart => {
  const done = styled(figure, look, false);
  assert(done.is === "chart");
  return done;
};
const told = (plot: Plot) => plot.hits().map(({ tell }) => {
  const { head, rows } = tell();
  return [head, ...rows.map(({ name, words }) => `${name} ${words}`)].join(", ");
});
const pathsOf = (plot: Plot, is: string) => plot.shapes.flatMap((shape) => (shape.is === is && "path" in shape ? [shape.path] : []));

const range = (at: number, low: number, middle: number, high: number): Spread =>
  ({ at, low, from: middle, middle, to: middle, high, far: [], said: [said("Average", middle)] });
const averages = figureOf({ across: words("Mon", "Tue", "Sun") }, { is: "boxes", series: 0, style: "range", boxes: [range(0, 10, 12, 14), range(1, 20, 25, 30), range(2, 18, 18, 18)] });

test("an average stands on its range, and one without a range is only a dot", () => {
  const plot = drawn(averages);
  assert.deepEqual(told(plot), ["Mon, Average 12", "Tue, Average 25", "Sun, Average 18"]);
  // Two ranges, each with a short line at both ends, and three dots.
  assert.equal(pathsOf(plot, "whiskers").join("").match(/M/g)!.length, 6);
  assert.equal(pathsOf(plot, "signs").join("").match(/M/g)!.length, 3);
  for (const { chosen } of plot.hits()) assert(chosen.is === "box" && chosen.box.high > 9);
  assert.equal(numbersOf(averages), "name,average,low,high\nMon,12,10,14\nTue,25,20,30\nSun,18,18,18\n");
  assert.deepEqual(told(drawn(looked(averages, { order: ["Sun", "Mon"] }))), ["Sun, Average 18", "Mon, Average 12"]);
  const part = plot.partOf!(plot.right * 0.4, plot.right)!;
  assert.deepEqual(told(drawn(closerTo(averages, part))), ["Tue, Average 25", "Sun, Average 18"]);
});
