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

test("a correlation is orange below zero, blue above, and says its number", () => {
  const cell = (up: number, across: number, value: number): Extract<Mark, { is: "cells" }>["cells"][number] => (
    { up, across, tone: "main", strength: (value + 1) / 2, words: [value], name: `${"abc"[up]} and ${"abc"[across]}`, said: said("Correlation", value) });
  const plain = chart(
    [{ is: "cells", cells: [cell(0, 0, 1), cell(1, 0, -1), cell(2, 0, 0.9161), cell(2, 1, 0)], ramp: { from: -1, to: 1, middle: 0, name: "" } }],
    { across: words("a", "b", "c"), up: words("a", "b", "c"), series: [] },
  );
  const cells = (plot: Plot) => plot.shapes.flatMap((shape) => (shape.is === "cell" ? [shape] : []));
  assert.deepEqual(cells(drawn(plain)).map(({ fill }) => fill), ["#3987e5", "#e8794c", "#3980d6", "#383838"]);
  assert.deepEqual(cells(drawn(plain)).map(({ words }) => words[0]), ["1", "-1", "0.92", "0.00"]);
  assert.equal(told(drawn(plain))[2], "c and a, Correlation 0.916");
  // Other colours still have their middle at zero.
  const green = cells(looked(plain, { amounts: { colour: "green" } })).map(({ fill }) => fill);
  assert(green[0] !== "#3987e5" && green[1] !== green[0] && green[3] !== green[2]);
  assert.equal(cells(looked(plain, { format: "0.0" }))[2]!.words[0], "0.9");
});

test("small charts have each row in every pair, and bars where a column meets itself", () => {
  const bins = (...values: number[]) => values.map((value, i) => ({ from: i, to: i + 1, value, said: said("Rows", value) }));
  const plain = chart([{ is: "pairs", series: 0, columns: [{ name: "a", bins: bins(1, 2) }, { name: "b", bins: bins(3, 0) }], rows: [[0, 0], [2, 1], [1, null]] }], {
    across: words("a", "b"), up: words("a", "b"),
  });
  assert.deepEqual(told(drawn(plain)), ["a 0 to 1, Rows 1", "a 1 to 2, Rows 2", "b 0, a 0", "b 1, a 2", "a 0, b 0", "a 2, b 1", "b 0 to 1, Rows 3", "b 1 to 2, Rows 0"]);
  const hits = drawn(plain).hits();
  // A higher number is higher up, and more to the right.
  assert(hits[3]!.at.x > hits[2]!.at.x && hits[3]!.at.y < hits[2]!.at.y);
  assert(hits.every(({ at: { x, y } }) => x >= 0 && x <= 330 && y >= 0 && y <= 146));
  assert.deepEqual(looked(plain, { names: { a: "Cups" } }).labels.map(({ words }) => words), ["Cups", "b"]);
});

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

test("the area of a circle is the amount, all of it is inside, and the smallest one below the pointer counts", () => {
  const bubble = (at: number, value: number, size: number, name = "") => ({ at, value, size, name });
  const long = "A very long name that has no room beside anything at all";
  const bubbles = [bubble(5, 50, 100, "Ana"), bubble(5, 51, 1, "Ben"), bubble(0, 0, 25, "Cem"), bubble(10, 100, 0, long)];
  const plain = chart([{ is: "bubbles", series: 0, bubbles, size: "guests" }], { series: [{ name: "cups", colour: "blue" }] });
  const plot = drawn(plain);
  const path = plot.shapes.flatMap((shape) => (shape.is === "bubbles" ? [shape.path] : []))[0]!;
  // Largest first. The one for nothing still can be found.
  assert.deepEqual([...path.matchAll(/a([\d.]+),/g)].filter((_, i) => i % 2 === 0).map(([, r]) => Number(r)), [18, 9, 2, 2]);
  assert.deepEqual(told(plot), ["Cem, x 0, cups 0, guests 25", "Ana, x 5, cups 50, guests 100", "Ben, x 5, cups 51, guests 1", `${long}, x 10, cups 100, guests 0`]);
  const { hits, find } = wake(plot);
  const at = (i: number): [number, number] => [hits[i]!.at.x, hits[i]!.at.y];
  assert(at(0)[0] >= 9 && at(0)[1] + 9 <= plot.bottom + 0.1);
  assert.deepEqual([find(...at(0)), find(...at(2)), find(at(1)[0] - 15, at(1)[1])], [0, 2, 1]);
  assert.deepEqual(hits[1]!.row, [5, 50]);
  // Ben is on Ana, whose name has the place beside both.
  const names = plot.labels.filter(({ isClear }) => isClear).map(({ words }) => words);
  assert.deepEqual(names, ["Ana", "Cem"]);
  assert.deepEqual(told(looked(plain, { names: { guests: "People" } }))[0], "Cem, x 0, cups 0, People 25");
  assert.equal(told(looked(plain, { up: { scale: "log" } })).length, 3);
});

test("a name that has no room on the right stands on the left, and else nowhere", () => {
  const bubbles = [{ at: 0, value: 1, size: 1, name: "left" }, { at: 1, value: 1, size: 1, name: "right" }];
  const labels = (all: typeof bubbles) => drawn(chart([{ is: "bubbles", series: 0, bubbles: all, size: "z" }])).labels.filter(({ isClear }) => isClear);
  assert.deepEqual(labels(bubbles).map(({ words, anchor }) => `${words} ${anchor}`), ["left start", "right end"]);
  assert.deepEqual(labels(Array.from({ length: 60 }, (_, i) => ({ at: i, value: 1, size: 1, name: "covered" }))), []);
});

test("a hexagon has a stronger colour for more rows, and says its middle", () => {
  const hexagons = [{ at: 0, value: 0, rows: 1 }, { at: 0.5, value: 0.5, rows: 10 }, { at: 8, value: 4, rows: 4 }];
  const plain = chart([{ is: "hexagons", name: "cups", hexagons, wide: 1, high: 1, all: 15, ramp: { from: 1, to: 10, name: "rows" } }], { series: [] });
  const plot = drawn(plain);
  const colours = plot.shapes.flatMap((shape) => (shape.is === "hexagons" ? [shape.colour] : []));
  assert.equal(new Set(colours).size, 3);
  assert.deepEqual(told(plot), [
    "x 0, cups 0, Rows 1 of 15, Share of all 6.7%", "x 0.5, cups 0.5, Rows 10 of 15, Share of all 66.7%", "x 8, cups 4, Rows 4 of 15, Share of all 26.7%",
  ]);
  const { hits, find } = wake(plot);
  hits.forEach(({ at: { x, y } }, i) => assert.equal(find(x, y), i));
  // Between them there is nothing.
  assert.equal(find((hits[1]!.at.x + hits[2]!.at.x) / 2, hits[2]!.at.y), null);
  // All of each is inside.
  const path = plot.shapes.flatMap((shape) => (shape.is === "hexagons" ? [shape.path] : [])).join("");
  for (const [, x, y] of path.matchAll(/([\d.-]+),([\d.-]+)/g)) {
    assert(Number(x) >= -0.1 && Number(x) <= plot.right + 0.1 && Number(y) >= plot.top - 0.1 && Number(y) <= plot.bottom + 0.1, `${x},${y}`);
  }
  // A single one is not as wide as the chart.
  const alone = drawn(chart([{ is: "hexagons", name: "cups", hexagons: [{ at: 3, value: 3, rows: 2 }], wide: 1e-15, high: 1e-15, all: 2, ramp: { from: 1, to: 2, name: "rows" } }]));
  const [chosen] = alone.hits();
  assert.equal(told(alone)[0], "x 3, cups 3, Rows 2 of 2, Share of all 100%");
  assert(chosen!.on!.size === 4);
  const other = looked(plain, { amounts: { colour: "green", to: 5 } }).shapes.flatMap((shape) => (shape.is === "hexagons" ? [shape.colour] : []));
  assert(!other.includes(colours[0]!));
});

test("a hexagon on an axis of days is called like the nearest day", () => {
  const DAY = 86_400_000;
  const hexagons = [0.8, 2.4, 4].map((day) => ({ at: day * DAY, value: 1, rows: 1 }));
  const of = (is_day: boolean) => drawn(chart(
    [{ is: "hexagons", name: "cups", hexagons, wide: 0.8 * DAY, high: 1, all: 3, ramp: { from: 1, to: 2, name: "rows" } }],
    { across: { name: "day", is: "time", is_day } },
  )).hits().map(({ tell }) => tell().head);
  assert.deepEqual(of(true), ["2 January 1970", "3 January 1970", "5 January 1970"]);
  assert.equal(of(false)[0], "1 January 1970, 19:12");
});
