// The marks of charts about relations and models.

import assert from "node:assert/strict";
import { test } from "node:test";
import type { Axis, Chart, Figure, Mark, Said } from "../src/parts/chart/figure.ts";
import { styled, type Look } from "../src/parts/chart/look.ts";
import { plotOf, type Plot } from "../src/parts/chart/plot.ts";
import { wake } from "../src/parts/chart/pointer.ts";

const number: Axis = { name: "x", is: "number", from: null, to: null, is_whole: false };
const words = (...words: string[]): Axis => ({ name: null, is: "words", words });
const chart = (marks: Mark[], more: Partial<Chart> = {}): Chart => ({
  across: number, up: number, series: [{ name: "New", colour: "blue" }, { name: "Old", colour: "grey" }], marks, ...more,
});
const drawn = (chart: Chart, hidden?: Set<number>): Plot => {
  const plot = plotOf(chart, 330, 162, hidden);
  assert(typeof plot !== "string", String(plot));
  return plot;
};
const looked = (chart: Chart, look: Look): Plot => {
  const figure: Figure = { about: "", left_out: [], now: [], is: "chart", ...chart };
  const done = styled(figure, look, false);
  assert(done.is === "chart");
  return drawn(done);
};
const told = (plot: Plot) => plot.hits().map(({ tell }) => {
  const { head, rows } = tell();
  return [head, ...rows.map(({ name, words }) => `${name} ${words}`)].join(", ");
});
const said = (name: string, value: number): Said[] => [{ name, value }];

const compared = chart(
  [
    { is: "lengths", series: 0, lengths: [{ up: 0, value: 0.8, said: said("New", 0.8) }, { up: 1, value: 0.5, said: said("New", 0.5) }] },
    { is: "lengths", series: 1, lengths: [{ up: 0, value: 0.6, said: said("Old", 0.6) }, { up: 1, value: 0.7, said: said("Old", 0.7) }] },
  ],
  { across: { ...number, from: 0, to: 1 }, up: words("Right", "Recall") },
);

test("lying bars of two series stand below each other in their row", () => {
  const plot = drawn(compared);
  assert.deepEqual(told(plot), ["Right, New 0.8", "Right, Old 0.6", "Recall, New 0.5", "Recall, Old 0.7"]);
  const boxes = plot.hits().flatMap(({ chosen }) => (chosen.is === "box" ? [chosen.box] : []));
  boxes.slice(1).forEach(({ y }, i) => assert(boxes[i]!.y + boxes[i]!.high < y));
  // The scale ends where the axis does, and not with the longest bar.
  assert(Math.abs(boxes[0]!.wide / boxes[3]!.wide - 0.8 / 0.7) < 1e-9);
  assert.equal(plot.labels.filter(({ words }) => words === "Right").length, 1);
  const { find } = wake(plot);
  assert.deepEqual(boxes.map(({ x, y, high }) => find(x + 200, y + high / 2)), [0, 1, 2, 3]);
  // Without one of them, the other one has the row for itself.
  assert.deepEqual(told(drawn(compared, new Set([0]))), ["Right, Old 0.6", "Recall, Old 0.7"]);
});

test("the range of a lying bar goes along with it, and its number stands behind both", () => {
  const plain = chart(
    [
      { is: "lengths", series: 0, lengths: [{ up: 0, value: 3, said: [] }, { up: 1, value: -2, said: [] }] },
      { is: "reaches", reaches: [{ up: 0, from: 2, to: 5 }, { up: 1, from: -3, to: -1 }] },
    ],
    { up: words("a", "b"), series: [{ name: "n", colour: "blue" }] },
  );
  const reaches = (plot: Plot) => plot.shapes.flatMap((shape) => (shape.is === "reaches" ? [shape.path] : []))[0]!;
  const path = reaches(drawn(plain));
  const ends = [...path.matchAll(/M([\d.]+),([\d.]+)H([\d.]+)/g)].map((all) => all.slice(1).map(Number));
  assert.equal(ends.length, 2);
  const label = drawn(plain).labels.find(({ words }) => words === "3")!;
  assert(Math.abs(label.x - ends[0]![2]! - 6) < 0.1);
  // Turned around, each range is still at its own bar.
  const turned = [...reaches(looked(plain, { order: ["b", "a"] })).matchAll(/M([\d.]+),([\d.]+)H([\d.]+)/g)].map((all) => all.slice(1).map(Number));
  assert.deepEqual(turned.find(([from]) => from === ends[0]![0])![1], ends[1]![1]);
});
