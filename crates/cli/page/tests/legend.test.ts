// Which series of a chart somebody left out.

import assert from "node:assert/strict";
import { test } from "node:test";
import type { Axis, Chart } from "../src/parts/chart/figure.ts";
import { hiddenIn, turned } from "../src/parts/chart/legend.ts";

const number: Axis = { name: null, is: "number", from: null, to: null, is_whole: false };
const chart = (names: string[], more: Partial<Chart> = {}): Chart => ({
  across: number, up: number, series: names.map((name) => ({ name, colour: "blue" })),
  marks: names.map((_, series) => ({ is: "line", series, points: [[0, 1]] })), ...more,
});
const three = chart(["Tea", "Coffee", "Cocoa"]);
const NONE: ReadonlySet<string> = new Set();
const names = (of: Chart, left: ReadonlySet<string>) => [...hiddenIn(of, left)].map((i) => of.series[i]!.name);

test("a series that was left out is known by its name after a run", () => {
  const left = turned(three, NONE, 1);
  assert.deepEqual(names(three, left), ["Coffee"]);
  assert.deepEqual(names(chart(["Coffee", "Tea"]), left), ["Coffee"]);
  assert.deepEqual(names(chart(["Tea", "Water"]), left), []);
  assert.deepEqual(names(three, turned(three, left, 1)), []);
});

test("the only one that is left always shows", () => {
  const left = turned(three, turned(three, NONE, 0), 1);
  assert.deepEqual(names(three, left), ["Tea", "Coffee"]);
  assert.equal(turned(three, left, 2), left);
  assert.deepEqual(names(chart(["Tea"]), left), []);
  // Both were left out, so both show again, and a press leaves out the one that was pressed.
  const two = chart(["Tea", "Coffee"]);
  assert.deepEqual(names(two, left), []);
  assert.deepEqual(names(two, turned(two, left, 0)), ["Tea"]);
  // One without anything drawn does not count.
  const empty = { ...two, marks: two.marks.slice(0, 1) };
  assert.equal(turned(empty, NONE, 0), NONE);
});

test("nothing is left out where no legend could bring it back", () => {
  const left = turned(three, NONE, 1);
  assert.deepEqual(names({ ...three, finish: { legend: "none" } }, left), []);
  assert.deepEqual(names({ ...three, is_split: true }, left), []);
});

test("two with one name are still two", () => {
  const twins = chart(["Tea", "Tea", "Coffee"]);
  assert.deepEqual([...hiddenIn(twins, turned(twins, NONE, 1))], [1]);
});
