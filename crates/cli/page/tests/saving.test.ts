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

test("a table is saved as it is read, without the bars that only show its numbers", () => {
  const sheet: Figure = {
    is: "table", about: "", left_out: [], now: [],
    heads: [{ name: "shop", is_number: false }, { name: "", is_number: false }, { name: "cups", is_number: true }],
    rows: [
      { name: "Harbour", kind: "plain", cells: [{ is: "bar", from: 0, to: 1 }, { is: "value", value: 1284, weight: "plain" }] },
      { name: "Market", kind: "plain", cells: [{ is: "bar", from: 0, to: 0 }, { is: "empty" }] },
    ],
  };
  assert.equal(numbersOf(sheet), "shop,cups\nHarbour,1284\nMarket,\n");
  const twice: Figure = { ...sheet, heads: sheet.heads.map((head) => ({ ...head, name: "cups" })) };
  assert.equal(numbersOf(twice), "cups,cups 2\nHarbour,1284\nMarket,\n");
});

test("two columns with one name are both there, and the second one has another name", () => {
  const two = [{ name: "Tea", colour: "blue" }, { name: "Coffee", colour: "orange" }];
  const axis = (name: string): Axis => ({ is: "words", name, words: ["north"] });
  const bars = figure({
    across: axis("group"), series: two,
    marks: [{ is: "bars", series: 0, points: [[0, 3]], rows: [9] }, { is: "bars", series: 1, points: [[0, 4]], rows: [8] }],
  });
  assert.equal(numbersOf(bars), "group,group 2,cups,rows\nnorth,Tea,3,9\nnorth,Coffee,4,8\n");
  const rows = figure({ across: axis("rows"), up: { ...number, name: "value" }, marks: [{ is: "bars", series: 0, points: [[0, 3]], rows: [9] }] });
  assert.equal(numbersOf(rows), "rows,value,rows 2\nnorth,3,9\n");
  // One that is called so already keeps its name.
  const pairs = figure({ marks: [{ is: "pairs", series: 0, columns: ["a", "a", "a 2"].map((name) => ({ name, bins: [] })), rows: [[1, 2, 3]] }] });
  assert.equal(numbersOf(pairs), "a,a 3,a 2\n1,2,3\n");
  // The same column of two marks is one, also if only one of them has a name in front.
  const named = figure({
    across: { ...number, name: "name" }, marks: [{ is: "dots", series: 0, points: [[1, 5]], names: ["Bern"] }, { is: "line", series: 0, points: [[2, 6]] }],
  });
  assert.equal(numbersOf(named), "name,name 2,cups\nBern,1,5\n,2,6\n");
});

test("marks keep the columns that are called like something of the text or the image", () => {
  const said = [{ name: "words", value: "own" }, { name: "kind", value: 7 }];
  const about = { about: "", left_out: [], now: [], kind: "kind", series: [{ name: "drink", colour: "blue" }] };
  assert.equal(numbersOf({ ...about, is: "text", pieces: [{ text: "tea", mark: { series: 0, said } }] }), "words,kind,words 2,kind 2\ntea,drink,own,7\n");
  const image = { file: "a.png", name: "a", said: [{ name: "file", value: "of the row" }, { name: "sure", value: 1 }] };
  const place = { left: 1, top: 2, right: 3, bottom: 4, series: 0, said: [{ name: "sure", value: 2 }, { name: "left", value: "door" }] };
  assert.equal(
    numbersOf({ ...about, is: "images", of: "photos", unit: "pixels", images: [{ ...image, places: [place] }] }),
    "file,name,file 2,sure,kind,left,top,right,bottom,sure 2,left 2\na.png,a,of the row,1,drink,1,2,3,4,2,door\n",
  );
});

test("a file is called like its card, with a name that every system can write", () => {
  assert.equal(nameOf("Cups / day: “Köln”?"), "cups-day-köln");
  assert.equal(nameOf("..\\..\\x"), "x");
  assert.equal(nameOf("???"), "chart");
});
