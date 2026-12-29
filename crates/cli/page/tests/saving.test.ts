import assert from "node:assert/strict";
import { test } from "node:test";
import type { Axis, Chart, Figure } from "../src/parts/chart/figure.ts";
import { numbersOf } from "../src/parts/saving/numbers.ts";
import { nameOf } from "../src/parts/saving/save.ts";

const number: Axis = { is: "number", name: "cups", from: null, to: null, is_whole: false };
const figure = (chart: Partial<Chart>): Figure => ({
  is: "chart", about: "", left_out: [], now: [], across: { is: "time", name: "day", is_day: true }, up: number, series: [{ name: "Tea", colour: "blue" }], marks: [], ...chart,
});

test("the numbers of a chart have the names of its columns, and days as other programs read them", () => {
  const day = Date.UTC(2026, 0, 5);
  const points: [number, number | null][] = [[day, 3.25], [day + 86_400_000, null]];
  assert.equal(numbersOf(figure({ marks: [{ is: "bars", series: 0, points, rows: [2, 0] }] })), "day,cups,rows\n2026-01-05,3.25,2\n2026-01-06,,0\n");
  const two = figure({
    series: [{ name: "Tea", colour: "blue" }, { name: "Coffee, black", colour: "orange" }],
    marks: [{ is: "line", series: 0, points: points.slice(0, 1) }, { is: "line", series: 1, points: points.slice(0, 1) }],
  });
  assert.equal(numbersOf(two), 'day,group,cups\n2026-01-05,Tea,3.25\n2026-01-05,"Coffee, black",3.25\n');
});

test("words with quotes stay one value, and what only helps to read is left out", () => {
  const across: Axis = { is: "words", name: null, words: ['A "big" one\nof two'] };
  assert.equal(numbersOf(figure({ across, marks: [{ is: "bars", series: 0, points: [[0, 1]] }, { is: "line", series: 0, points: [[0, 1]], is_guide: true }] })),
    'name,cups\n"A ""big"" one\nof two",1\n');
  assert.equal(numbersOf({ is: "nothing", why: "empty", about: "", left_out: [], now: [] }), null);
});

test("a file is called like its card, with a name that every system can write", () => {
  assert.equal(nameOf("Cups / day: “Köln”?"), "cups-day-köln");
  assert.equal(nameOf("..\\..\\x"), "x");
  assert.equal(nameOf("???"), "chart");
});
