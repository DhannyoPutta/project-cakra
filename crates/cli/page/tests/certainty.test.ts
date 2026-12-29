// The charts about how sure something is, and the one about where things go.

import assert from "node:assert/strict";
import { test } from "node:test";
import { closerTo } from "../src/parts/chart/closer.ts";
import type { Axis, Chart, Figure, Mark, Said, Spread } from "../src/parts/chart/figure.ts";
import { styled, type Look } from "../src/parts/chart/look.ts";
import { plotOf, type Plot } from "../src/parts/chart/plot.ts";
import { wake } from "../src/parts/chart/pointer.ts";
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

const estimates = (is_ratio: boolean, ...all: [from: number, value: number, to: number, is_overall?: boolean][]): Mark => ({
  is: "estimates", series: 0, is_ratio,
  estimates: all.map(([from, value, to, is_overall = false], up) => ({ up, from, value, to, is_overall, said: [said("percent", value)] })),
});
const shops = figureOf({ across: { ...NUMBER, name: "percent" }, up: words("Harbour", "Station", "Overall") }, estimates(false, [3, 8, 16], [-11, -3, 5], [3, 6, 9, true]));
const labelsOf = ({ labels }: Plot) => labels.map(({ words }) => words);

test("estimates stand on their ranges, with the overall one as a diamond", () => {
  const plot = drawn(shops, 300);
  assert.deepEqual(labelsOf(plot), ["Harbour", "+8", "Station", "-3", "Overall", "+6", "the same", "-10", "10"]);
  assert.deepEqual(told(plot), ["Harbour, percent 8", "Station, percent -3", "Overall, percent 6"]);
  // The dashed line is above its words.
  const rule = Number(/^M([\d.]+),/.exec(pathsOf(plot, "rule")[0]!)![1]);
  assert(Math.abs(rule - plot.labels.find(({ words }) => words === "the same")!.x) < 0.1);
  const [squares, diamond] = pathsOf(plot, "bars") as [string, string];
  assert.deepEqual([squares.match(/M/g)!.length, diamond.match(/L/g)!.length], [2, 3]);
  // Nothing reaches the numbers on the right.
  const ends = [...pathsOf(plot, "whiskers")[0]!.matchAll(/H([\d.]+)/g)].map(([, x]) => Number(x));
  assert(Math.max(...ends) < 300 - 2 * 6.6, String(ends));
  assert.equal(plot.partOf, undefined);
  assert.equal(numbersOf(shops), "name,percent,low,high\nHarbour,8,3,16\nStation,-3,-11,5\nOverall,6,3,9\n");
});

test("other names, another order and own colours hold for estimates", () => {
  const plot = drawn(looked(shops, { order: ["Overall", "Harbour"], names: { Overall: "All shops" }, colours: { Harbour: "orange" }, format: "0%" }));
  assert.deepEqual(labelsOf(plot).slice(0, 4), ["All shops", "+600%", "Harbour", "+800%"]);
  const colours = plot.shapes.flatMap((shape) => (shape.is === "bars" ? [shape.colour] : []));
  assert.deepEqual(colours, ["var(--colours-seriesOrange)", "var(--colours-text)"]);
});

test("twice as much is as far from no difference as half of it", () => {
  const plot = drawn(figureOf({ up: words("a") }, estimates(true, [0.25, 0.5, 4])), 330);
  const x = Object.fromEntries(plot.labels.filter(({ y }) => y > plot.bottom).map(({ x, words }) => [words, x])) as Record<string, number>;
  assert.deepEqual(Object.keys(x).sort(), ["0.5", "2", "the same"]);
  assert(Math.abs(x["the same"]! * 2 - x["0.5"]! - x["2"]!) < 0.1);
  assert(labelsOf(plot).includes("0.5"));
  // From very little to very much, and nothing that differs at all.
  assert(labelsOf(drawn(figureOf({ up: words("a") }, estimates(true, [1e-9, 1, 1e9])))).length <= 8);
  assert(!pathsOf(drawn(figureOf({ up: words("a") }, estimates(false, [0, 0, 0]))), "bars").join("").includes("NaN"));
});

const stays = figureOf(
  { across: { ...NUMBER, name: "months" }, up: { ...NUMBER, from: 0, to: 100 }, percent: "up", series: [{ name: "Share", colour: "blue" }] },
  {
    is: "line", series: 0, is_steps: true, is_falling: true, rows: [4, 4, 2, 1], points: [[0, 100], [1, 75], [3, 37.5], [4, 0]],
    said: [100, 75, 37.5, 0].map((percent) => [said("Share", { percent })]),
  },
  { is: "area", series: 0, is_steps: true, is_guide: true, points: [[0, 100, 100], [1, 30, 100], [3, 0, 90], [4, null, null]] },
);

test("who still is there goes down in steps from 100%, with its band", () => {
  const plot = drawn(stays);
  assert.deepEqual(told(plot), ["months 0, Share 100%", "months 1, Share 75%", "months 3, Share 37.5%", "months 4, Share 0%"]);
  const [line, band] = [pathsOf(plot, "line")[0]!, pathsOf(plot, "area")[0]!];
  // It begins on top, and each value holds until the next one.
  assert(line.startsWith(`M3,${plot.top}V${plot.top}H`), line);
  assert.equal(line.match(/H/g)!.length, 3);
  // Four corners below and four above for the two steps, and three times two in all, because the end has none.
  assert.equal(band.split("L").length, 12, band);
  assert(!band.includes("NaN"));
  // The last step of the band goes on until the next place.
  assert(band.includes(`${plot.hits()[3]!.at.x},`));
  const near = drawn(closerTo(stays, plot.partOf!(plot.right * 0.2, plot.right * 0.8)!));
  assert.deepEqual(told(near), ["months 1, Share 75%", "months 3, Share 37.5%"]);
  assert.equal(numbersOf(stays)!.split("\n")[1], "0,100,4,,");
});

const place = (up: number, stage: number, value: number, colour = "blue") => ({ up, stage, value, colour, said: [said("visitors", value)] });
const stream = (from: number, to: number, value: number) => ({ from, to, value, said: [said("visitors", { count: value, all: 100, of: "Walked by", is_amount: true })] });
const visits = figureOf({ up: words("Walked by", "Website", "Ordered", "Looked") }, {
  is: "streams", series: 0,
  places: [place(0, 0, 100), place(1, 0, 60, "orange"), place(2, 1, 90), place(3, 1, 70, "grey")],
  streams: [stream(0, 2, 60), stream(0, 3, 40), stream(1, 2, 30), stream(1, 3, 30)],
});

test("bands are as wide as their amounts and stand on each other at both ends", () => {
  const plot = drawn(visits);
  assert.deepEqual(told(plot), [
    "Walked by, visitors 100", "Walked by to Ordered, visitors 60 of 100, Share of Walked by 60%", "Walked by to Looked, visitors 40 of 100, Share of Walked by 40%",
    "Website, visitors 60", "Website to Ordered, visitors 30 of 100, Share of Walked by 30%", "Website to Looked, visitors 30 of 100, Share of Walked by 30%",
    "Ordered, visitors 90", "Looked, visitors 70",
  ]);
  const boxes = plot.hits().flatMap(({ chosen }) => (chosen.is === "box" ? [chosen.box] : []));
  const [walked, website, ordered, looked] = boxes as [typeof boxes[0], typeof boxes[0], typeof boxes[0], typeof boxes[0]];
  assert(Math.abs(walked!.high / website!.high - 100 / 60) < 1e-9);
  assert(boxes.every((box) => box!.y >= 0 && box!.y + box!.high <= plot.height));
  // At its beginning, the second band of `Walked by` is below the first one, and at its end on top of the other one.
  const { find } = wake(plot);
  const at = (x: number, y: number) => { const hit = find(x, y); return hit === null ? null : told(plot)[hit]!.split(",")[0]; };
  assert.equal(at(12, walked!.y + walked!.high * 0.9), "Walked by to Looked");
  assert.equal(at(288, looked!.y + 5), "Walked by to Looked");
  assert.equal(at(288, ordered!.y + ordered!.high - 3), "Website to Ordered");
  // Between the bands there is nothing.
  assert.equal(at(150, 1), null);
  assert.deepEqual(plot.shapes.map((shape) => ("colour" in shape ? shape.colour : "")).slice(0, 4).map((colour) => colour!.slice(-5, -1)), ["Blue", "Blue", "ange", "ange"]);
  assert.equal(plot.partOf, undefined);
  assert.equal(numbersOf(visits), "from,to,value\nWalked by,Ordered,60\nWalked by,Looked,40\nWebsite,Ordered,30\nWebsite,Looked,30\n");
});

test("names of places from both sides do not meet, and very small ones have room", () => {
  const long = figureOf({ up: words("A very long name of a place", "Another very long name here") }, { is: "streams", series: 0, places: [place(0, 0, 5), place(1, 1, 5)], streams: [stream(0, 1, 5)] });
  const [one, , other] = drawn(long).labels as [Plot["labels"][0], unknown, Plot["labels"][0]];
  assert(one!.x + one!.words.length * 6.6 < other!.x - other!.words.length * 6.6, `${one!.words} ${other!.words}`);
  // One large place and seven that are almost nothing.
  const names = Array.from({ length: 9 }, (_, i) => `p${i}`);
  const values = names.map((_, i) => (i < 2 ? 1000 : 0.001));
  const small = figureOf({ up: words(...names) }, {
    is: "streams", series: 0, places: [place(0, 0, 1000), ...names.slice(1).map((_, i) => place(i + 1, 1, values[i + 1]!))],
    streams: names.slice(1).map((_, i) => stream(0, i + 1, values[i + 1]!)),
  });
  const plot = drawn(small);
  const ys = plot.labels.filter(({ words }) => /^p[1-8]/.test(words)).map(({ y }) => y).sort((a, b) => a - b);
  assert.equal(ys.length, 8);
  ys.slice(1).forEach((y, i) => assert(y - ys[i]! >= 13, String(ys)));
  assert(ys.at(-1)! <= plot.height + 1);
  const boxes = plot.hits().flatMap(({ chosen }) => (chosen.is === "box" ? [chosen.box!] : []));
  assert(boxes.every((box) => box.high >= 1 && box.y + box.high <= plot.height));
  // Also a thin one can be found.
  assert.equal(plot.hits().length, 17);
});

test("only some places in another order keep what goes between them", () => {
  const plot = drawn(looked(visits, { order: ["Website", "Walked by", "Ordered"], names: { Ordered: "Bought" }, colours: { Website: "teal" } }));
  assert.deepEqual(told(plot).map((one) => one.split(",")[0]), ["Website", "Website to Bought", "Walked by", "Walked by to Bought", "Bought"]);
  assert(plot.shapes.some((shape) => shape.is === "streams" && shape.colour === "var(--colours-seriesTeal)"));
  assert.equal(typeof plotOf(looked(visits, { order: ["Ordered"] }), 300, 160), "string");
});
