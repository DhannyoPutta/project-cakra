// The charts about directions, rows by many numbers, trees and networks.

import assert from "node:assert/strict";
import { test } from "node:test";
import { closerTo } from "../src/parts/chart/closer.ts";
import type { Axis, Chart, Figure, Mark, Said } from "../src/parts/chart/figure.ts";
import { styled, type Look } from "../src/parts/chart/look.ts";
import { plotOf, type Plot } from "../src/parts/chart/plot.ts";
import { wake } from "../src/parts/chart/pointer.ts";
import { numbersOf } from "../src/parts/saving/numbers.ts";

const NUMBER: Axis = { is: "number", name: null, from: null, to: null, is_whole: false };
const said = (name: string, value: Said["value"]): Said => ({ name, value });
const figureOf = (chart: Partial<Chart>, ...marks: Mark[]): Figure & Chart => ({
  is: "chart", about: "", left_out: [], now: [], across: NUMBER, up: NUMBER, series: [{ name: "Length", colour: "blue" }], marks, ...chart,
});
const drawn = (chart: Chart, width = 330, height = 162): Plot => {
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
const pathsOf = (plot: Plot) => plot.shapes.flatMap((shape) => ("path" in shape ? [shape.path] : []));
const numbersIn = (path: string) => [...path.matchAll(/-?[\d.]+/g)].map(Number);

const arrow = (at: number, value: number, right: number, up: number) => ({ at, value, right, up, said: [said("north", value), said("Length", Math.hypot(right, up))] });
const water = figureOf({ across: { ...NUMBER, name: "east" } }, { is: "arrows", series: 0, arrows: [arrow(0, 0, 1, 0), arrow(2, 1, 0, 2), arrow(4, 0, 0, 0)] });

test("arrows are as long as what they stand for, with their middle at their place", () => {
  const plot = drawn(water);
  assert.deepEqual(told(plot), ["east 0, north 0, Length 1", "east 2, north 1, Length 2", "east 4, north 0, Length 0"]);
  const [level, upright, still] = plot.hits().map(({ chosen }) => (chosen.is === "path" ? chosen.path : ""));
  const [x1, y1, x2, y2] = numbersIn(level!) as [number, number, number, number];
  const [a1, b1, a2, b2] = numbersIn(upright!) as [number, number, number, number];
  assert.equal(y1, y2);
  assert.equal(a1, a2);
  assert(x2 > x1 && b2 < b1, "to the right, and up");
  assert(Math.abs((b1 - b2) / (x2 - x1) - 2) < 0.02);
  assert(Math.abs((x1 + x2) / 2 - plot.hits()[0]!.at.x) < 0.1);
  assert(still!.includes("a0.8"), "without a length it is a dot");
  assert.equal(plot.key!.words, "is 2");
  assert(Math.abs(plot.key!.wide - (b1 - b2)) < 0.2);
  // Nothing sticks out.
  for (const path of pathsOf(plot)) assert(numbersIn(path)[0]! >= 0);
  assert.equal(numbersOf(water), "east,north,Length\n0,0,1\n2,1,2\n4,0,0\n");
});

test("arrows have a look, a closer look and no odd numbers", () => {
  const orange = drawn(looked(water, { colours: { Length: "orange" }, format: "0.0 km" }));
  assert.equal(orange.key!.words, "is 2.0 km");
  assert.notEqual(JSON.stringify(orange.shapes), JSON.stringify(drawn(water).shapes));
  const part = drawn(water).partOf!(0, 200)!;
  assert.equal(drawn(closerTo(water, part)).hits().length, 2);
  const tens = looked(water, { across: { scale: "log" } });
  assert.deepEqual(tens.left_out, ["1 value not above 0 left out"]);
  for (const arrows of [[arrow(0, 0, 0, 0)], [arrow(-1.7e308, 0, 1e308, 0), arrow(1.7e308, 1, 0, 1e308)]]) {
    assert(!pathsOf(drawn(figureOf({}, { is: "arrows", series: 0, arrows }))).join("").includes("NaN"));
  }
  assert.equal(wake(drawn(water)).find(-50, -50), null);
});

const threads = (series: number, middles: (number | null)[], ...lines: (number | null)[][]): Mark => ({ is: "threads", series, ends: [[0, 10], [-5, 5], [3, 3]], middles, rows: lines.length, lines });
const coffees = figureOf(
  { across: { is: "words", name: null, words: ["acidity", "body", "price"] }, series: [{ name: "Ethiopia", colour: "blue" }, { name: "Brazil", colour: "orange" }] },
  threads(0, [5, 0, 3], [0, -5, 3], [10, 5, 3]), threads(1, [2, null, 3], [2, null, 3]),
);

test("each row is a line over the scales, and the thick one is the median", () => {
  const plot = drawn(coffees);
  assert.deepEqual(told(plot), [
    "Ethiopia, median of 2 rows, acidity 5, body 0, price 3", "Brazil, median of 1 row, acidity 2, body empty, price 3",
    "Ethiopia, one row, acidity 0, body -5, price 3", "Ethiopia, one row, acidity 10, body 5, price 3", "Brazil, one row, acidity 2, body empty, price 3",
  ]);
  assert.deepEqual(plot.labels.map(({ words }) => words), ["acidity", "10", "0", "body", "5", "-5", "price", "3"]);
  const { find } = wake(plot);
  // On the way from one scale to the next, and not only at its points.
  assert.equal(find(2 + 163 * 0.25, 113), 0);
  assert.equal(find(2 + 163 / 2, 182), 2);
  assert.equal(find(2 + 163 / 2, 160), null);
  // Without colours, dashes tell the groups apart.
  assert.deepEqual(plot.shapes.map(({ is }) => is), ["threads", "looseThreads", "scales", "line", "line", "line", "longDashes"]);
  const [, brazil] = pathsOf(plot);
  assert.equal(brazil!.match(/M/g)!.length, 2, "an empty number is a gap");
  assert.equal(numbersOf(coffees), "group,acidity,body,price\nEthiopia,0,-5,3\nEthiopia,10,5,3\nBrazil,2,,3\n");
});

test("scales can have another order and other names, and groups can be left out", () => {
  const turned = looked(coffees, { order: ["price", "acidity"], names: { price: "€", Brazil: "BR" } });
  assert.deepEqual(told(drawn(turned)).slice(0, 2), ["Ethiopia, median of 2 rows, € 3, acidity 5", "BR, median of 1 row, € 3, acidity 2"]);
  assert.deepEqual(turned.left_out, ["only some are shown"]);
  const plot = plotOf(coffees, 330, 162, new Set([0]));
  assert(typeof plot !== "string" && plot.hits().length === 2);
});
