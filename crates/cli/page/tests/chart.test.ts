import assert from "node:assert/strict";
import { test } from "node:test";
import { amountOf } from "../src/parts/chart/colours.ts";
import type { Axis, Cell, Chart, Figure, Mark, Spread } from "../src/parts/chart/figure.ts";
import { plotOf, type Plot } from "../src/parts/chart/plot.ts";
import { wake } from "../src/parts/chart/pointer.ts";
import { goalOf, trailOf } from "../src/parts/chart/trail.ts";
import { numberWords, percentWords, rowsOf, ticksIn, ticksOf, timeWords, valueWords } from "../src/parts/chart/words.ts";
import { figureOf, type Drawn, type Layered } from "../src/views/layers.ts";
import type { Way } from "../src/views/views.ts";

const DAY = 86_400_000;
const layer = (way: Way, points: Drawn["points"], across: Drawn["across"] = "day", name = "cups"): Layered => ({
  way, name, colour: "blue", drawn: { across, points, all_rows: points.length, is_part: false },
});
const chartOf = (figure: Figure): Chart => {
  assert(figure.is === "chart", JSON.stringify(figure));
  return figure;
};
const drawn = (chart: Chart, hidden?: Set<number>): Plot => {
  const plot = plotOf(chart, 300, 150, hidden);
  assert(typeof plot !== "string", String(plot));
  return plot;
};
const plot = (...all: Layered[]) => drawn(chartOf(figureOf(all, "n")));
/** What the box says for each thing that can be chosen. */
const told = (plot: Plot) => plot.hits().map(({ tell }) => {
  const { head, rows } = tell();
  return [head, ...rows.map(({ name, words }) => `${name} ${words}`)].join(", ");
});
const pathOf = ({ shapes }: Plot, at = 0) => {
  const shape = shapes[at]!;
  assert("path" in shape);
  return shape.path;
};
const below = ({ labels, height }: Plot) => labels.filter(({ y }) => y === height - 4).map(({ words }) => words);
const beside = ({ labels, width }: Plot) => labels.filter(({ x, anchor }) => x === width && anchor === "end").map(({ words }) => words);

test("the scale has a few round numbers around everything", () => {
  for (const [low, high, ticks] of [
    [62, 190, [50, 100, 150, 200]],
    [0, 7, [0, 2.5, 5, 7.5]],
    [0, 1, [0, 0.5, 1]],
    [-3, 12, [-5, 0, 5, 10, 15].slice(0, 5)],
    [0.1, 0.3, [0.1, 0.2, 0.3]],
    [5, 5, [0, 2, 4, 6].slice(0, 4)],
    [0, 0, [0, 1]],
    [-8, -8, [-10, -5, 0]],
    [1e6, 3e6, [1e6, 2e6, 3e6]],
  ] as [number, number, number[]][]) {
    const found = ticksOf(low, high);
    assert(found.length >= 2 && found.length <= 4, `${low} to ${high}: ${found}`);
    assert(found[0]! <= low && found.at(-1)! >= high, `${low} to ${high}: ${found}`);
    if (ticks.length <= 4) assert.deepEqual(found, ticks);
  }
});

test("numbers from left to right are round and inside of the ends", () => {
  assert.deepEqual(ticksIn(0, 10, 6, false), [0, 2, 4, 6, 8, 10]);
  assert.deepEqual(ticksIn(1.3, 9.2, 4, false), [2, 4, 6, 8]);
  assert.deepEqual(ticksIn(0, 3, 6, true), [0, 1, 2, 3]);
  assert.deepEqual(ticksIn(-1.7e308, 1.7e308, 6, false), []);
});

test("a line goes from left to right, and a gap stays a gap", () => {
  const found = plot(layer("line", [[0, [1]], [DAY, [2]], [2 * DAY, [null]], [3 * DAY, [4]]]));
  assert.equal(found.shapes.length, 1);
  assert.match(pathOf(found), /^M[\d.]+,[\d.]+L[\d.]+,[\d.]+M[\d.]+,[\d.]+h0$/);
  assert.deepEqual(told(found), ["1 January 1970, cups 1", "2 January 1970, cups 2", "3 January 1970, cups empty", "4 January 1970, cups 4"]);
  assert.deepEqual(below(found), ["1 January", "4 January"]);
});

test("a year is only below if there are several", () => {
  assert.deepEqual(below(plot(layer("line", [[0, [1]], [400 * DAY, [2]]]))), ["1 January 1970", "5 February 1971"]);
  assert.equal(timeWords(DAY / 2 + 61_000, false), "1 January 1970, 12:01:01");
  assert.equal(timeWords(DAY / 2 + 240, false), "1 January 1970, 12:00");
  assert.equal(timeWords(DAY / 2 + 240, false, true, true), "1 January 1970, 12:00:00.24");
  assert.equal(timeWords(DAY / 2 + 1_000.125, false, false, true), "1 January, 12:00:01.000125");
  assert.equal(timeWords(DAY / 2, false, true, true), "1 January 1970, 12:00");
  assert.equal(timeWords(1e16, true), "1.00e+16");
});

test("the newest place has only what goes that far", () => {
  const sold = layer("line", [[0, [5]], [DAY, [6]]], "day", "Sold");
  const ahead = layer("line", [[DAY, [6]], [2 * DAY, [7.25]]], "day", "Forecast");
  const found = plot(sold, ahead);
  assert.deepEqual(told(found), ["1 January 1970, Sold 5", "2 January 1970, Sold 6, Forecast 6", "3 January 1970, Forecast 7.25"]);
  assert.deepEqual(found.newest(), [{ name: "", value: "3 January" }, { name: "Forecast", value: "7.25" }]);
});

test("bars begin at nothing, also those that go down, and stand next to each other", () => {
  const found = plot(
    layer("bars", [["Mon", [90]], ["Tue", [-20]]], "word"),
    layer("bars", [["Mon", [100]], ["Tue", [80]]], "word"),
  );
  assert(beside(found).includes("0"));
  // Where each begins, how wide it is without its corners, and how high.
  const boxes = found.shapes.flatMap((_, i) =>
    [...pathOf(found, i).matchAll(/M([\d.]+),([\d.]+)h([\d.]+)a([\d.]+)[^v]*v([\d.]+)/g)].map((all) => {
      const [x, y, wide, round, high] = all.slice(1).map(Number) as [number, number, number, number, number];
      return { left: x - round, right: x + wide + round, top: y, bottom: y + high + 2 * round };
    }));
  assert.equal(boxes.length, 4);
  const [monday, tuesday, other] = [boxes[0]!, boxes[1]!, boxes[2]!];
  assert(Math.abs(monday.bottom - tuesday.top) < 0.3, "both touch the line of nothing");
  assert(monday.right <= other.left, "no bar covers another one");
  assert(boxes.every(({ left, right }) => left >= 0 && right <= found.right));
});

test("few words stand each below its place, and of many only the ends", () => {
  const words = (many: number) => Array.from({ length: many }, (_, i): [string, number[]] => [`w${i}`, [i]]);
  assert.equal(below(plot(layer("bars", words(4), "word"))).length, 4);
  assert.deepEqual(below(plot(layer("bars", words(90), "word"))), ["w0", "w89"]);
  const long = plot(layer("bars", [["a".repeat(300), [1]], ["b", [2]]], "word"));
  assert(below(long)[0]!.endsWith("…") && below(long)[0]!.length < 30);
});

test("a band is one area with both edges", () => {
  const found = plot(layer("band", [[1, [10, 20]], [2, [12, 24]]], "number", "likely"));
  assert.equal(found.shapes[0]!.is, "area");
  assert.equal(pathOf(found).match(/L/g)!.length, 3);
  assert.equal(told(found)[0], "n 1, likely 10 to 20");
});

test("what cannot be drawn is said", () => {
  const say = (...all: Layered[]) => {
    const figure = figureOf(all, "n");
    return figure.is === "nothing" ? figure.why : String(plotOf(chartOf(figure), 300, 150));
  };
  assert.match(say(layer("line", [])), /nothing to draw/);
  assert.match(say(layer("line", [[0, [null]]])), /nothing to draw/);
  assert.match(say(layer("line", [[0, [1]]]), layer("bars", [["a", [1]]], "word")), /do not fit/);
  // One row alone, and days together with times.
  assert.equal(told(plot(layer("line", [[0, [3]]]))).length, 1);
  const both = told(plot(layer("line", [[0, [3]]]), layer("line", [[DAY / 2 + 60_000, [3]]], "time")));
  assert.deepEqual(both, ["1 January 1970, 00:00, cups 3", "1 January 1970, 12:01, cups 3"]);
});

test("a part of the points is never taken for all of them", () => {
  const part = layer("line", [[0, [3]]]);
  part.drawn = { ...part.drawn, all_rows: 5000, is_part: true };
  assert.deepEqual(figureOf([part], "day").left_out, ["1 of 5,000 points shown"]);
});

test("numbers can be read, and a year has no comma", () => {
  assert.deepEqual([1234.567, 0.012345, 0, -5, 1e20, 2e-9].map(numberWords), ["1,234.57", "0.0123", "0", "-5", "1.00e+20", "2.00e-9"]);
  assert.equal(told(plot(layer("line", [[2025, [1]], [2026, [2]]], "number")))[1], "n 2026, cups 2");
  assert(beside(plot(layer("line", [[1, [0]], [2, [42_000]]], "number"))).some((words) => words === "40K"));
});

test("a percentage comes with its count, and never says all or nothing where it is only nearly so", () => {
  assert.deepEqual([0, 0.04, 16.83, 99.95, 100].map(percentWords), ["0%", "under 0.1%", "16.8%", "over 99.9%", "100%"]);
  const value = { count: 17, all: 101, of: "row" };
  assert.deepEqual(rowsOf({ name: "Rows", value }), [{ name: "Rows", words: "17 of 101" }, { name: "Share of row", words: "16.8%" }]);
  assert.equal(valueWords(value), "17 of 101 (16.8%)");
  assert.equal(valueWords({ count: 0, all: 0, of: "row" }), "0 of 0 (none)");
});

test("the pointer finds the next place, and outside of the chart the last one", () => {
  const found = plot(layer("line", [[0, [1]], [1, [2]], [2, [4]]], "number"));
  const { hits, find } = wake(found);
  assert.equal(find(-50, 20), 0);
  assert.equal(find(hits[1]!.at.x + 3, 900), 1);
  assert.equal(find(9999, 0), 2);
});

test("of dots, the nearest one counts, and only if it is near", () => {
  const many = Array.from({ length: 20_000 }, (_, i): [number, number[]] => [i % 173, [(i * 7919) % 997]]);
  const { hits, find } = wake(plot(layer("points", many, "number")));
  assert.equal(hits.length, many.length);
  for (const [x, y] of [[20, 30], [111, 77], [250, 120]] as const) {
    const far = (at: { x: number; y: number }) => Math.hypot(at.x - x, at.y - y);
    const nearest = Math.min(...hits.map(({ at }) => far(at)));
    assert(Math.abs(far(hits[find(x, y)!]!.at) - nearest) < 1e-9);
  }
  const few = wake(plot(layer("points", [[0, [0]], [10, [10]]], "number")));
  assert.equal(few.find(150, 60), null);
  assert.equal(few.find(few.hits[0]!.at.x + 9, few.hits[0]!.at.y - 9), 0);
});

test("a place says all that is there", () => {
  const line = layer("line", [["Ana", [50]]], "word", "goal");
  const twice = plot(layer("points", [["Ana", [90]], ["Ana", [10]], ["Bo", [20]]], "word"), line);
  assert.deepEqual(told(twice), ["Ana, cups 90, 10, goal 50", "Bo, cups 20"]);
  const many = plot(layer("points", [1, 2, 3, 4, 5].map((n) => ["Ana", [n]] as [string, number[]]), "word"), line);
  assert.equal(told(many)[0], "Ana, cups 5 values from 1 to 5, goal 50");
});

test("words of two layers stand in the order of both", () => {
  const words = (...all: string[]) => layer("line", all.map((word, i) => [word, [i]]), "word");
  const order = (...all: Layered[]) => {
    const { across } = chartOf(figureOf(all, "n"));
    assert(across.is === "words");
    return across.words.join(" ");
  };
  assert.equal(order(words("Feb", "Mar"), words("Jan", "Feb", "Mar")), "Jan Feb Mar");
  assert.equal(order(words("Mon", "Tue"), words("Sat", "Sun")), "Mon Tue Sat Sun");
  assert.equal(order(words("a", "d"), words("a", "b", "c", "d", "e")), "a b c d e");
  // If they do not agree, no line goes backwards.
  const across = [...pathOf(plot(words("a", "b", "c"), words("c", "b", "a")), 1).matchAll(/([\d.]+),/g)].map(([, x]) => Number(x));
  assert.deepEqual(across, across.toSorted((a, b) => a - b));
});

test("numbers that are nearly the same, or as far apart as they can be, still have a scale", () => {
  for (const [low, high] of [[0.3, 0.1 + 0.2], [-1.7e308, 1.7e308], [1_000_100, 1_000_300], [5e-324, 1e-323], [1e15, 1e15 + 2]] as [number, number][]) {
    const found = plot(layer("line", [[0, [low]], [DAY, [high]]]));
    assert.doesNotMatch(pathOf(found), /NaN|Infinity/, `${low} to ${high}`);
    const words = beside(found);
    assert.equal(new Set(words).size, words.length, `${low} to ${high}: ${words}`);
    assert(found.lines.length >= 2 && found.lines.every(Number.isFinite));
  }
  const wide = plot(layer("line", [[-1.7e308, [1]], [1.7e308, [2]]], "number"));
  assert.doesNotMatch(pathOf(wide), /NaN|Infinity/);
});

test("a finer line next to bars does not make them thin", () => {
  const bars = layer("bars", [0, 30, 60].map((day) => [day * DAY, [day + 1]]));
  const line = layer("line", Array.from({ length: 61 }, (_, day) => [day * DAY, [day]]));
  const wide = (plot: Plot) => Number(/h([\d.]+)/.exec(pathOf(plot, plot.shapes.findIndex(({ is }) => is === "bars")))![1]);
  assert.equal(wide(plot(bars, line)), wide(plot(bars)));
  const one = plot(layer("bars", [[30 * DAY, [5]]]), line);
  assert(wide(one) > 10 && one.hits()[0]!.at.x < 30);
});

test("whoever leaves a series out gets the room for the rest", () => {
  const figure = chartOf(figureOf([layer("line", [[0, [1]], [DAY, [3]]]), layer("line", [[0, [1000]], [DAY, [1200]]], "day", "all")], "day"));
  assert(beside(drawn(figure)).includes("1,500"));
  const rest = drawn(figure, new Set([1]));
  assert.deepEqual(beside(rest), ["1", "2", "3"]);
  assert.deepEqual(told(rest), ["1 January 1970, cups 1", "2 January 1970, cups 3"]);
});

const bins = (edges: number[], counts: number[], isWhole = false): Chart => ({
  across: { name: null, is: "number", from: edges[0]!, to: edges.at(-1)!, is_whole: isWhole },
  up: { name: null, is: "number", from: 0, to: null, is_whole: false },
  series: [{ name: "minutes", colour: "blue" }],
  marks: [
    { is: "bins", series: 0, bins: counts.map((value, i) => ({ from: edges[i]!, to: edges[i + 1]!, value, said: [{ name: "Rows", value: { count: value, all: 40, of: "all" } }] })) },
    { is: "rule", is_upright: true, at: 1.25, name: "half is below" },
  ],
});

test("a histogram says the range of each bar, and the whole height of it can be pointed at", () => {
  const found = drawn(bins([0, 0.5, 1, 1.5, 2], [10, 0, 20, 10]));
  assert.deepEqual(told(found)[2], "1 to 1.5, Rows 20 of 40, Share of all 50%");
  assert.equal(wake(found).find(found.right / 8, found.top + 1), 0);
  assert.equal(found.labels.at(-1)!.words, "half is below 1.25");
  assert.deepEqual(told(drawn(bins([0, 1, 2], [3, 4], true))), [
    "0, Rows 3 of 40, Share of all 7.5%", "1, Rows 4 of 40, Share of all 10%",
  ]);
  assert.match(told(drawn(bins([10, 15, 20], [3, 4], true)))[0]!, /^10 to 14,/);
});

const cell = (across: number, up: number, count: number, all: number): Cell => ({
  across, up, tone: across === up ? "main" : "wrong", strength: count / all, words: [count, { percent: (count / all) * 100 }],
  name: `${up} ${across}`, said: [{ name: "Rows", value: { count, all, of: "row" } }],
});
const matrix = (words: string[]): Chart => ({
  across: { name: "predicted", is: "words", words },
  up: { name: null, is: "words", words },
  series: [{ name: "Right", colour: "blue" }, { name: "Wrong", colour: "orange" }],
  marks: [{ is: "cells", cells: words.flatMap((_, up) => words.map((_, across) => cell(across, up, 1 + across, 10))) }],
});

test("cells have their words as far as there is room", () => {
  const few = drawn(matrix(["Coffee", "Tea"]));
  const first = few.shapes[0]!;
  assert(first.is === "cell");
  assert.deepEqual(first.words, ["1", "10%"]);
  const { find } = wake(few);
  assert.equal(find(first.box.x + 5, first.box.y + 5), 0);
  assert.equal(find(2, 2), null);
  const many = drawn(matrix(Array.from({ length: 20 }, (_, i) => `class number ${i}`)));
  assert(many.shapes.every((shape) => shape.is === "cell" && shape.box.x + shape.box.wide <= 300));
  assert(many.labels.every(({ words }) => words.length < 20));
  assert(many.height > few.height);
});

test("words can be read on every colour of an amount", () => {
  const light = (hex: string) => {
    const parts = [1, 3, 5].map((at) => Number.parseInt(hex.slice(at, at + 2), 16) / 255);
    const [r, g, b] = parts.map((one) => (one <= 0.03928 ? one / 12.92 : ((one + 0.055) / 1.055) ** 2.4)) as [number, number, number];
    return 0.2126 * r + 0.7152 * g + 0.0722 * b;
  };
  for (const [tone, own] of [["main"], ["wrong"], ["main", "teal"], ["main", "#7a7a7a"]] as const) {
    for (let share = 0; share <= 1; share += 0.01) {
      const { fill, ink } = amountOf(tone, share, own);
      const [one, other] = [light(fill), light(ink)].toSorted((a, b) => b - a) as [number, number];
      assert((one + 0.05) / (other + 0.05) >= 4.5, `${tone} ${share}: ${fill} ${ink}`);
    }
  }
});

const NUMBERS: Axis = { is: "number", name: null, from: null, to: null, is_whole: false };
const DAYS: Axis = { is: "words", name: null, words: ["Mon", "Tue"] };
const COLOURS = ["blue", "orange", "teal"] as const;
const made = (marks: Mark[], rest: Partial<Chart> = {}): Chart => ({
  across: DAYS, up: NUMBERS, series: ["Coffee", "Tea", "Cake"].map((name, i) => ({ name, colour: COLOURS[i]! })), marks, ...rest,
});
const barsOf = (...all: [number, number][]): Mark[] =>
  all.map(([mon, tue], series) => ({ is: "bars", series, points: [[0, mon], [1, tue]] }));
/** The upper and the lower edge of each bar. */
const edges = (plot: Plot, at: number) => [...pathOf(plot, at).matchAll(/M[\d.]+,([\d.]+)h[^a]+a([\d.]+)[^v]*v([\d.]+)/g)]
  .map(([, y, round, high]) => [Number(y), Number(y) + Number(high) + 2 * Number(round)] as [number, number]);

test("shares fill the whole height, and are worked out again without the one that is left out", () => {
  const chart = made(barsOf([6, 0], [3, 0], [1, 0]), { bars: "shares" });
  const found = drawn(chart);
  assert.deepEqual(beside(found), ["0%", "50%", "100%"]);
  assert.deepEqual(told(found).slice(0, 3), [
    "Coffee, Mon, Value 6 of 10, Share of Mon 60%", "Tea, Mon, Value 3 of 10, Share of Mon 30%", "Cake, Mon, Value 1 of 10, Share of Mon 10%",
  ]);
  assert(Math.abs(edges(found, 2)[0]![0] - found.top) < 0.2 && Math.abs(edges(found, 0)[0]![1] - found.bottom) < 1.2);
  // A day without anything has no shares.
  assert.equal(told(found)[3], "Coffee, Tue, Value 0 of 0, Share of Tue none");
  assert.doesNotMatch(pathOf(found), /NaN|Infinity/);
  const rest = drawn(chart, new Set([0]));
  assert.equal(told(rest)[0], "Tea, Mon, Value 3 of 4, Share of Mon 75%");
  assert(Math.abs(edges(rest, 1)[0]![0] - rest.top) < 0.2);
});

test("on each other, bars above and below nothing go their own way", () => {
  const found = drawn(made(barsOf([10, 5], [-4, 5], [20, 5]), { bars: "stacked" }));
  // With something below nothing, there are no shares.
  assert.deepEqual(told(found).slice(0, 3), ["Coffee, Mon, Value 10", "Tea, Mon, Value -4", "Cake, Mon, Value 20"]);
  const cups = drawn(made(barsOf([10, 5], [30, 5]), { bars: "stacked", what: "cups" }));
  assert.equal(told(cups)[1], "Tea, Mon, cups 30 of 40, Share of Mon 75%");
  // Everything above and below the bars belongs to the nearest one.
  const { find, hits } = wake(cups);
  assert.deepEqual([1, 149].map((y) => hits[find(20, y)!]!.tell().head), ["Tea, Mon", "Coffee, Mon"]);
  assert.equal(cups.newest().at(-1)!.value, "10");
  const [coffee, tea, cake] = [0, 1, 2].map((i) => edges(found, i)[0]!) as [[number, number], [number, number], [number, number]];
  assert(cake[1] <= coffee[0], "the third one stands on the first one");
  assert(tea[0] >= coffee[1], "the second one hangs below");
});

test("an average says how many rows are in it", () => {
  const one: Mark = { is: "bars", series: 0, points: [[0, 4.2], [1, 3]], rows: [23, 1] };
  assert.equal(told(drawn(made([one])))[0], "Mon, Coffee 4.2, Rows 23");
  const both = drawn(made([one, { ...one, series: 1 }]));
  assert.equal(told(both)[1], "Tue, Coffee 3 (1 row), Tea 3 (1 row)");
});

const spread = (at: number, middle: number, far: number[] = []): Spread => ({
  at, low: middle - 3, from: middle - 1, middle, to: middle + 1, high: middle + 3, far, said: [{ name: "Median", value: middle }, { name: "Middle half", value: { from: middle - 1, to: middle + 1 } }],
});

test("a box has room for what is far away", () => {
  const found = drawn(made([{ is: "boxes", series: 0, boxes: [spread(0, 5, [40]), spread(1, 6)] }]));
  assert.deepEqual(found.shapes.map(({ is }) => is), ["whiskers", "boxes", "middles", "far"]);
  assert(Number(beside(found).at(-1)) >= 40);
  assert.equal(beside(found)[0], "0");
  assert.equal(told(found)[1], "Tue, Median 6, Middle half 5 to 7");
  assert.deepEqual(found.newest().map(({ value }) => valueWords(value)), ["Tue", "6", "5 to 7"]);
  // The box can be thin, so its whole column counts.
  assert.equal(wake(found).find(found.right - 5, found.bottom - 1), 1);
});

const lying = (words: string[], values: number[]): Chart =>
  made([{ is: "lengths", series: 0, lengths: values.map((value, up) => ({ up, value, said: [{ name: "cups", value }] })) }], {
    across: NUMBERS, up: { is: "words", name: null, words },
  });

test("lying bars stay beside their names, whatever these and the numbers are", () => {
  for (const values of [[5, 2, 1], [3, -2, -8], [0, 0, 0], [1e300, 1, 0]]) {
    const found = drawn(lying(["Cappuccino with a lot of milk and sugar", "b", ""], values));
    assert.doesNotMatch(pathOf(found), /NaN|Infinity/, String(values));
    assert(found.labels.every(({ x, words }) => x >= 0 && x + words.length * 6.6 <= 310), JSON.stringify(found.labels));
    assert.equal(found.hits().length, 3);
  }
  const found = drawn(lying(["a", "b"], [4, 2]));
  assert.equal(wake(found).find(5, found.height - 5), 1);
  assert(drawn(lying(Array.from({ length: 50 }, (_, i) => `w${i}`), Array.from({ length: 50 }, (_, i) => i))).height < 1100);
});

test("names of events do not cover each other, and the pointer says all of them", () => {
  const event = (at: number, name: string): Mark => ({ is: "rule", is_upright: true, at, name, is_event: true });
  const line: Mark = { is: "line", series: 0, points: Array.from({ length: 30 }, (_, day) => [day * DAY, day]) };
  const names = ["new menu", "rain", "a very long name of something that happened", "holiday"];
  const found = drawn(made([line, ...names.map((name, i) => event((10 + i) * DAY, name))], { across: { is: "time", name: null, is_day: true } }));
  const shown = found.labels.filter(({ y }) => y === 20);
  assert(shown.length >= 1 && shown.length < 4);
  assert.equal(found.shapes.filter(({ is }) => is === "event").length, 4);
  assert.equal(told(found)[12], `13 January 1970, Coffee 12, Event ${names[2]}`);
});

test("points of a curve can be reached from farther away, and a guide says nothing", () => {
  const curve: Mark = { is: "line", series: 0, points: [[0, 0], [10, 80], [100, 100]], said: [[], [{ name: "Found", value: 8 }], []] };
  const guess: Mark = { is: "line", series: 1, points: [[0, 0], [100, 100]], is_dashed: true, is_guide: true };
  const found = drawn(made([curve, guess], { across: { ...NUMBERS, from: 0, to: 100 }, answers: "nearest" }));
  assert.deepEqual(found.shapes.map(({ is }) => is), ["line", "dashes"]);
  assert.equal(found.hits().length, 3);
  const { hits, find } = wake(found);
  assert.equal(find(hits[1]!.at.x + 25, hits[1]!.at.y + 10), 1);
  assert.equal(told(found)[1], "Coffee, Found 8");
  assert.equal(find(150, 70), null);
});

test("very many points are a cloud, and waking them takes less than a frame", () => {
  const cloud = made([{ is: "dots", series: 0, points: Array.from({ length: 20_000 }, (_, i) => [i % 173, (i * 7919) % 997]) }], { across: { ...NUMBERS, name: "t" } });
  const found = drawn(cloud);
  assert.deepEqual(found.shapes.map(({ is }) => is), ["cloud"]);
  const times = Array.from({ length: 9 }, () => {
    const from = performance.now();
    wake(found);
    return performance.now() - from;
  });
  const middle = times.toSorted((a, b) => a - b)[4]!;
  // The target is 16 ms. A busy computer gets three times that here, and the browser test measures it.
  assert(middle < 48, `${middle} ms`);
});

test("below a large number, a goal can be passed and a line needs two points", () => {
  const over = goalOf(120, 100, "cups", 200);
  assert.equal(told(over)[0], "cups, Reached 120 of 100, Share of goal 120%");
  assert(over.shapes.every((shape) => "path" in shape && !/NaN|Infinity|-/.test(shape.path.split("h")[0]!)));
  assert.equal(goalOf(-5, 100, "cups", 200).shapes.length, 1);
  const axis: Axis = { is: "time", name: null, is_day: true };
  assert.equal(trailOf({ across: axis, points: [[0, 5], [DAY, null]] }, "cups", 200), null);
  const small = trailOf({ across: axis, points: [[0, 5], [DAY, null], [2 * DAY, 7]] }, "cups", 200)!;
  assert.deepEqual(told(small), ["1 January 1970, cups 5", "3 January 1970, cups 7"]);
});

test("thousands of cells are a few shapes", () => {
  const words = (many: number) => Array.from({ length: many }, (_, i) => `${i}`);
  const cells = words(40).flatMap((_, up) => words(60).map((_, across): Cell => ({
    across, up, tone: "main", strength: (up * across) / 2301, words: [1], name: `${up}, ${across}`, said: [],
  })));
  const found = drawn(made([{ is: "cells", cells, ramp: { from: 0, to: 9, name: "cups" } }], {
    across: { is: "words", name: null, words: words(60) }, up: { is: "words", name: null, words: words(40) }, series: [],
  }));
  assert(found.shapes.length <= 61, String(found.shapes.length));
  assert.equal(found.hits().length, 2400);
  const xs = found.labels.filter(({ anchor }) => anchor === "middle").map(({ x }) => x);
  assert(xs.length > 5 && xs.every((x, i) => i === 0 || x - xs[i - 1]! > 14));
});

test("groups keep their names below, cut where there is little room", () => {
  const bars = (words: string[]) => below(drawn({
    across: { is: "words", name: null, words }, up: { is: "number", name: null, from: null, to: null, is_whole: false },
    series: [{ name: "trips", colour: "blue" }], marks: [{ is: "bars", series: 0, points: words.map((_, i) => [i, i + 1]) }],
  }));
  assert.deepEqual(bars(["Museum", "Harbour", "Station Square", "Park"]), ["Museum", "Harbour", "Station…", "Park"]);
  // The same words twice would be worse than none.
  assert.deepEqual(bars(["Station Square", "Station North", "Park", "Pier"]), ["Station Square", "Pier"]);
  assert.deepEqual(bars(Array.from({ length: 20 }, (_, i) => `Group ${i}`)), ["Group 0", "Group 19"]);
});
