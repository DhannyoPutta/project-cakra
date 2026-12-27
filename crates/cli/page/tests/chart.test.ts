import assert from "node:assert/strict";
import { test } from "node:test";
import { nearest, numberWords, plotOf, ticksOf, type Drawn, type Plot, type Series } from "../src/views/chart.ts";
import type { Way } from "../src/views/views.ts";

const DAY = 86_400_000;
const series = (way: Way, points: Drawn["points"], across: Drawn["across"] = "day", name = "cups"): Series => ({
  way, name, colour: "red", drawn: { across, points, all_rows: points.length, is_part: false },
});
const plot = (...all: Series[]): Plot => {
  const plot = plotOf(all, 300, 130);
  assert(typeof plot !== "string", String(plot));
  return plot;
};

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

test("a line goes from left to right, and a gap stays a gap", () => {
  const { marks, places, below, right } = plot(series("line", [[0, [1]], [DAY, [2]], [2 * DAY, [null]], [3 * DAY, [4]]]));
  assert.equal(marks.length, 1);
  assert.match(marks[0]!.path, /^M4,[\d.]+L[\d.]+,[\d.]+M[\d.]+,[\d.]+h0$/);
  assert.deepEqual(places.map(({ words }) => words), ["1970-01-01", "1970-01-02", "1970-01-03", "1970-01-04"]);
  assert.equal(places.at(-1)!.x, right);
  assert.equal(places[2]!.values[0]!.words, "empty");
  assert.deepEqual(below.map(({ words, anchor }) => [words, anchor]), [["1970-01-01", "start"], ["1970-01-04", "end"]]);
});

test("the newest place has only what goes that far", () => {
  const sold = series("line", [[0, [5]], [DAY, [6]]], "day", "Sold");
  const ahead = series("line", [[DAY, [6]], [2 * DAY, [7.25]]], "day", "Forecast");
  const { places } = plot(sold, ahead);
  assert.deepEqual(places.map(({ values }) => values.map(({ name, words }) => `${name} ${words}`)), [
    ["Sold 5"], ["Sold 6", "Forecast 6"], ["Forecast 7.25"],
  ]);
});

test("bars begin at nothing, also those that go down, and stand next to each other", () => {
  const { ticks, marks, right } = plot(
    series("bars", [["Mon", [90]], ["Tue", [-20]]], "word"),
    series("bars", [["Mon", [100]], ["Tue", [80]]], "word"),
  );
  assert(ticks.some(({ words }) => words === "0"));
  const starts = marks.flatMap(({ path }) => [...path.matchAll(/M([\d.]+),([\d.]+)V([\d.]+)h([\d.]+)/g)].map((all) => all.slice(1).map(Number)));
  assert.equal(starts.length, 4);
  const zero = starts[0]![1];
  assert(starts.every(([, from]) => from === zero));
  assert(starts[1]![2]! > zero! && starts[0]![2]! < zero!);
  const [first, second] = [starts[0]!, starts[2]!];
  assert(first[0]! + first[3]! <= second[0]!, "no bar covers another one");
  assert(starts.every(([x, , , wide]) => x! >= 4 && x! + wide! <= right));
});

test("few words stand each below its place, and of many only the ends", () => {
  const words = (many: number) => Array.from({ length: many }, (_, i): [string, number[]] => [`w${i}`, [i]]);
  assert.equal(plot(series("bars", words(4), "word")).below.length, 4);
  assert.deepEqual(plot(series("bars", words(90), "word")).below.map(({ words }) => words), ["w0", "w89"]);
});

test("a band is one area with both edges", () => {
  const { marks, places } = plot(series("band", [[1, [10, 20]], [2, [12, 24]]], "number", "likely"));
  assert.equal(marks[0]!.is, "area");
  assert.equal(marks[0]!.path.match(/L/g)!.length, 3);
  assert.equal(places[0]!.values[0]!.words, "10 to 20");
});

test("what cannot be drawn is said", () => {
  const say = (...all: Series[]) => plotOf(all, 300, 130);
  assert.match(String(say(series("line", []))), /nothing to draw/);
  assert.match(String(say(series("line", [[0, [null]]]))), /nothing to draw/);
  assert.match(String(say(series("line", [[0, [1]]]), series("bars", [["a", [1]]], "word"))), /do not fit/);
  // One row alone, and days together with times.
  assert.equal(plot(series("line", [[0, [3]]])).places.length, 1);
  const { places } = plot(series("line", [[0, [3]]]), series("line", [[DAY / 2 + 60_000, [3]]], "time"));
  assert.deepEqual(places.map(({ words }) => words), ["1970-01-01 00:00", "1970-01-01 12:01"]);
});

test("numbers can be read, and a year has no comma", () => {
  assert.deepEqual([1234.567, 0.012345, 0, -5, 1e20, 2e-9].map(numberWords), ["1,234.57", "0.0123", "0", "-5", "1.00e+20", "2.00e-9"]);
  assert.equal(plot(series("line", [[2025, [1]], [2026, [2]]], "number")).places[1]!.words, "2026");
  assert(plot(series("line", [[1, [0]], [2, [42_000]]], "number")).ticks.some(({ words }) => words === "40K"));
});

test("the pointer finds the next place", () => {
  const { places } = plot(series("line", [[0, [1]], [1, [2]], [2, [4]]], "number"));
  assert.equal(nearest(places, -50), 0);
  assert.equal(nearest(places, places[1]!.x + 3), 1);
  assert.equal(nearest(places, 9999), 2);
});

test("a place says all that is there", () => {
  const twice = plot(series("points", [["Ana", [90]], ["Ana", [10]], ["Bo", [20]]], "word"));
  assert.deepEqual(twice.places.map(({ values }) => values[0]!.words), ["90, 10", "20"]);
  assert.equal(twice.places[0]!.values[0]!.spots.length, 2);
  const many = plot(series("points", [1, 2, 3, 4, 5].map((n) => ["Ana", [n]] as [string, number[]]), "word"));
  assert.equal(many.places[0]!.values[0]!.words, "5 values from 1 to 5");
});

test("words of two layers stand in the order of both", () => {
  const words = (...all: string[]) => series("line", all.map((word, i) => [word, [i]]), "word");
  const order = (...all: Series[]) => plot(...all).places.map(({ words }) => words).join(" ");
  assert.equal(order(words("Feb", "Mar"), words("Jan", "Feb", "Mar")), "Jan Feb Mar");
  assert.equal(order(words("Mon", "Tue"), words("Sat", "Sun")), "Mon Tue Sat Sun");
  assert.equal(order(words("a", "d"), words("a", "b", "c", "d", "e")), "a b c d e");
  // If they do not agree, no line goes backwards.
  const { marks } = plot(words("a", "b", "c"), words("c", "b", "a"));
  const across = [...marks[1]!.path.matchAll(/([\d.]+),/g)].map(([, x]) => Number(x));
  assert.deepEqual(across, across.toSorted((a, b) => a - b));
});

test("numbers that are nearly the same, or as far apart as they can be, still have a scale", () => {
  for (const [low, high] of [[0.3, 0.1 + 0.2], [-1.7e308, 1.7e308], [1_000_100, 1_000_300], [5e-324, 1e-323], [1e15, 1e15 + 2]] as [number, number][]) {
    const { ticks, marks } = plot(series("line", [[0, [low]], [DAY, [high]]]));
    assert.doesNotMatch(marks[0]!.path, /NaN|Infinity/, `${low} to ${high}`);
    const words = ticks.map(({ words }) => words);
    assert.equal(new Set(words).size, words.length, `${low} to ${high}: ${words}`);
    assert(ticks.length >= 2 && ticks.every(({ y }) => Number.isFinite(y)));
  }
  const wide = plot(series("line", [[-1.7e308, [1]], [1.7e308, [2]]], "number"));
  assert.doesNotMatch(wide.marks[0]!.path, /NaN|Infinity/);
});

test("a finer line next to bars does not make them thin", () => {
  const bars = series("bars", [0, 30, 60].map((day) => [day * DAY, [day + 1]]));
  const line = series("line", Array.from({ length: 61 }, (_, day) => [day * DAY, [day]]));
  const wide = (plot: Plot) => Number(/h([\d.]+)/.exec(plot.marks.find(({ is }) => is === "bars")!.path)![1]);
  assert.equal(wide(plot(bars, line)), wide(plot(bars)));
  const one = plot(series("bars", [[30 * DAY, [5]]]), line);
  assert(wide(one) > 10 && one.places[0]!.x < 30);
});
