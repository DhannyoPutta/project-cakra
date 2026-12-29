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

const threads = (series: number, middles: (number | null)[], ...lines: (number | null)[][]): Mark => ({ is: "threads", series, ends: [[0, 10], [-5, 5], [3, 3]], middles, rows: lines.length, numbers: middles.map((_, i) => lines.filter((line) => line[i] !== null).length), lines });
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

test("a median of fewer rows than another one says so", () => {
  const some = figureOf({ across: { is: "words", name: null, words: ["acidity", "body", "price"] }, series: [{ name: "Rows", colour: "blue" }] }, threads(0, [5, 4, null], [0, 4, null], [10, null, null]));
  assert.equal(told(drawn(some))[0], "median, acidity 5 (2 rows), body 4 (1 row), price empty");
  const same = figureOf({ across: { is: "words", name: null, words: ["acidity", "body", "price"] }, series: [{ name: "Rows", colour: "blue" }] }, threads(0, [5, 4, null], [0, 4, null], [10, 4, null], [null, null, null]));
  assert.equal(told(drawn(same))[0], "median of 2 rows, acidity 5, body 4, price empty");
  // In another order, each keeps its own count.
  assert.equal(told(drawn(looked(some, { order: ["body", "acidity"] })))[0], "median, body 4 (1 row), acidity 5 (2 rows)");
});

test("scales can have another order and other names, and groups can be left out", () => {
  const turned = looked(coffees, { order: ["price", "acidity"], names: { price: "€", Brazil: "BR" } });
  assert.deepEqual(told(drawn(turned)).slice(0, 2), ["Ethiopia, median of 2 rows, € 3, acidity 5", "BR, median of 1 row, € 3, acidity 2"]);
  assert.deepEqual(turned.left_out, ["only some are shown"]);
  const plot = plotOf(coffees, 330, 162, new Set([0]));
  assert(typeof plot !== "string" && plot.hits().length === 2);
});

const branch = (up: number, from: number, colour = "blue") => ({ up, from, colour });
const beans = figureOf(
  { up: { is: "words", name: null, words: ["Sidamo", "Kenya", "Java"] }, series: [{ name: "Apart", colour: "blue" }] },
  { is: "joins", series: 0, joins: [
    { name: "Sidamo and Kenya", at: 1, colour: "blue", branches: [branch(0, 0), branch(1, 0)], said: [said("Apart", 1)] },
    { name: "3 together", at: 4, colour: "grey", branches: [branch(0.5, 1), branch(2, 0, "orange")], said: [said("Apart", 4), said("These", "Sidamo, Kenya, Java")] },
  ] },
  { is: "rule", is_upright: true, at: 2.5, name: "Where it is cut into 2 groups" },
);

test("what is alike meets near the names, and groups farther to the left", () => {
  const plot = drawn(beans);
  assert.deepEqual(told(plot), [
    "Sidamo and Kenya, Apart 1", "3 together, Apart 4, These Sidamo, Kenya, Java",
    "Sidamo, First meets others at 1", "Kenya, First meets others at 1", "Java, First meets others at 4",
  ]);
  const [near, last] = plot.hits();
  assert.equal(last!.at.x, 2);
  assert(near!.at.x > last!.at.x && near!.at.x < plot.right);
  const { find } = wake(plot);
  assert.equal(find(plot.right - 5, 12), 0);
  assert.equal(find(10, 12 + 0.5 * 20.5), 1);
  assert.equal(find(10, 12 + 1.2 * 20.5), null);
  assert.equal(find(plot.width - 5, 12 + 2 * 20.5), 4);
  assert.equal(plot.key!.words, "Where it is cut into 2 groups");
  assert.deepEqual(plot.shapes.filter(({ is }) => is === "line").map((one) => "colour" in one && one.colour), ["var(--colours-seriesBlue)", "var(--colours-seriesOrange)", "var(--colours-seriesGrey)"]);
  assert.equal(numbersOf(beans), 'name,apart,These,line,at\nSidamo and Kenya,1,,,\n3 together,4,"Sidamo, Kenya, Java",,\n,,,Where it is cut into 2 groups,2.5\n');
});

test("rows that are all the same are no odd numbers", () => {
  const same = drawn(figureOf({ up: { is: "words", name: null, words: ["a", "b"] } }, { is: "joins", series: 0, joins: [{ name: "a and b", at: 0, colour: "blue", branches: [branch(0, 0), branch(1, 0)], said: [] }] }));
  assert(!pathsOf(same).join("").includes("NaN"));
});

const node = (text: string, parent: number | null, level: number, more: object = {}) => ({
  text, parent, level, way: "", is_result: false, series: null, amount: null, score: null, below: 0, said: [said("guests", 1)], ...more,
});
const asked = figureOf(
  { across: { is: "words", name: null, words: [] }, up: { is: "words", name: null, words: [] }, series: [{ name: "Back", colour: "blue" }, { name: "Gone", colour: "orange" }] },
  { is: "tree", of: "guests", nodes: [
    node("waits long", null, 0, { amount: 600, score: 0.73, series: 0 }),
    node("has a card", 0, 1, { way: "yes", amount: 400, score: 0.8, series: 0, below: 1200 }),
    node("", 0, 1, { way: "no", amount: 200, score: 0.5, series: 1, is_result: true }),
  ] },
);

test("questions stand over their answers, and results have the colour of what they say", () => {
  const plot = drawn(asked);
  assert.deepEqual(plot.labels.map(({ words }) => words), ["waits long", "600 guests, 73% Back", "has a card", "400 guests, 80% Back", "yes", "1,200 more", "Gone", "50% of 200", "no"]);
  assert.deepEqual(plot.hits().map(({ tell }) => tell().head), ["waits long", "has a card", "Gone"]);
  const [first, second] = plot.shapes;
  assert(first?.is === "line" && second?.is === "line" && first.thick! > second.thick!);
  const [top, left, right] = plot.hits().map(({ area }) => area!);
  assert.equal(top!.x + top!.wide / 2, 165);
  assert(left!.x + left!.wide < right!.x && left!.x >= 0 && right!.x + right!.wide <= 330);
  const { find } = wake(plot);
  assert.equal(find(165, 20), 0);
  assert.equal(find(165, 60), null);
  const more = drawn(asked, 230).labels[1];
  assert.equal(more!.words, "600 guests, 73%");
  assert.equal(numbersOf(asked), "text,says,guests,score\nwaits long,Back,600,0.73\nhas a card,Back,400,0.8\n,Gone,200,0.5\n");
  const green = drawn(looked(asked, { colours: { Gone: "green" }, names: { Gone: "Away" } }));
  assert.equal(green.labels[6]!.words, "Away");
  assert.notEqual(JSON.stringify(green.shapes), JSON.stringify(plot.shapes));
});

test("a result whose colour stands for several says its own answer", () => {
  const several = figureOf(
    { series: [{ name: "Back", colour: "blue" }, { name: "6 others", colour: "grey" }] },
    { is: "tree", of: "guests", nodes: [
      node("waits long", null, 0, { amount: 600, score: 0.73, series: 1, says: "Late" }),
      node("", 0, 1, { series: 0, is_result: true }), node("", 0, 1, { amount: 9, series: 1, says: "Lost", is_result: true }),
    ] },
  );
  const plot = drawn(several);
  assert.deepEqual(plot.labels.map(({ words }) => words), ["waits long", "600 guests, 73% Late", "Back", "Lost", "9 guests"]);
  assert.equal(plot.hits()[2]!.tell().head, "Lost");
  assert.equal(numbersOf(several), "text,says,guests,score\nwaits long,Late,600,0.73\n,Back,,\n,Lost,9,\n");
});

test("a tree without amounts, or with very long words, still has room", () => {
  const plain = drawn(figureOf({ series: [] }, { is: "tree", of: "", nodes: [node("w".repeat(3000), null, 0), ...[1, 2, 3, 4, 5, 6].map((i) => node(`${i}`.repeat(99), 0, 1, { is_result: true }))] }));
  assert(plain.labels.every(({ words }) => words.length < 60));
  assert(!pathsOf(plain).join("").includes("NaN"));
  assert.equal(numbersOf(figureOf({ series: [] }, { is: "tree", of: "", nodes: [node("a", null, 0)] })), "text\na\n");
});

const knot = (up: number, series: number, across: number, down: number, value: number) => ({ up, series, across, down, value, said: [said("times", value)] });
const link = (from: number, to: number, value: number) => ({ from, to, value, said: [said("times", value)] });
const team = figureOf(
  { up: { is: "words", name: null, words: ["Ana", "Ben", "Cai"] }, series: [{ name: "Harbour", colour: "blue" }, { name: "Old town", colour: "orange" }] },
  { is: "links", knots: [knot(0, 0, 0, 0.5, 9), knot(1, 0, 0.5, 0.5, 7), knot(2, 1, 1, 0.5, 2)], links: [link(0, 1, 7), link(0, 2, 2)] },
);

test("whoever is chosen stays bright with its links, and a wide line is more", () => {
  const plot = drawn(team);
  assert.deepEqual(told(plot), ["Ana, Harbour, times 9", "Ben, Harbour, times 7", "Cai, Old town, times 2", "Ana and Ben, times 7", "Ana and Cai, times 2"]);
  const lines = plot.shapes.flatMap((shape) => (shape.is === "line" ? [shape.thick!] : []));
  assert.deepEqual(lines, [4.4, 1.6]);
  // A circle for one group, and a square for the other one.
  const [circles, squares] = plot.shapes.flatMap((shape) => (shape.is === "signs" ? [shape.path] : []));
  assert(circles!.includes("a") && squares!.includes("h") && !squares!.includes("a"));
  const [, ben] = plot.hits();
  assert(ben!.chosen.is === "lit");
  assert.deepEqual(ben!.chosen.labels.map(({ words }) => words), ["Ben", "Ana"]);
  const { find } = wake(plot);
  assert.equal(find(18, 117), 0);
  assert.equal(find(165, 117), 1);
  assert.equal(find(70, 119), 3);
  assert.equal(find(240, 119), 4);
  assert.equal(find(100, 40), null);
  assert.equal(numbersOf(team), "one,other,value\nAna,Ben,7\nAna,Cai,2\n");
});

test("a network has other names, signs and colours, and only names with room", () => {
  const other = looked(team, { names: { Ana: "A." }, marks: { Harbour: "ring" }, colours: { Harbour: "teal" } });
  assert.equal(told(drawn(other))[0], "A., Harbour, times 9");
  assert(drawn(other).shapes.some(({ is }) => is === "hollow"));
  const fewer = looked(team, { order: ["Cai", "Ana"] });
  assert.deepEqual(told(drawn(fewer)), ["Ana, Harbour, times 9", "Cai, Old town, times 2", "Ana and Cai, times 2"]);
  const crowd = Array.from({ length: 40 }, (_, i) => knot(i, 0, 0.5, i / 400, 1));
  const full = drawn(figureOf({ up: { is: "words", name: null, words: crowd.map((_, i) => `${i} ${"long ".repeat(500)}`) } }, { is: "links", knots: crowd, links: [] }));
  assert(full.labels.length > 0 && full.labels.length < 10);
  assert(full.labels.every(({ words }) => words.length < 40));
  assert(!pathsOf(full).join("").includes("NaN"));
});
