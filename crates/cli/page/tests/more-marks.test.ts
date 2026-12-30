// The marks of the thirteen charts that came later: places over time, parts of a series, groups that
// fit or not, reasons of a model, sounds and hills.

import assert from "node:assert/strict";
import { test } from "node:test";
import { contrast, read } from "../src/colour.ts";
import { closerTo } from "../src/parts/chart/closer.ts";
import { amountOf } from "../src/parts/chart/colours.ts";
import type { Axis, Chart, Figure, Mark } from "../src/parts/chart/figure.ts";
import { hasLegend } from "../src/parts/chart/legend.ts";
import { styled, type Look } from "../src/parts/chart/look.ts";
import { plotOf, type Plot } from "../src/parts/chart/plot.ts";
import { wake } from "../src/parts/chart/pointer.ts";
import { halfOf, paintOf } from "../src/parts/chart/swarms.ts";
import { numbersOf } from "../src/parts/saving/numbers.ts";
import { theme } from "../src/theme.ts";
import { themes } from "../src/wear.ts";

const NUMBER: Axis = { is: "number", name: null, from: null, to: null, is_whole: false };

const made = (marks: Mark[], more: Partial<Chart> = {}): Chart => ({ across: NUMBER, up: NUMBER, series: [{ name: "One", colour: "blue" }], marks, ...more });
const drawn = (chart: Chart, wide = 330): Plot => {
  const plot = plotOf(chart, wide, 162);
  assert(typeof plot !== "string", String(plot));
  for (const shape of plot.shapes) if ("path" in shape) assert(!/NaN|Infinity|undefined/.test(shape.path), shape.path);
  return plot;
};
const figureOf = (chart: Chart): Figure => ({ about: "", left_out: [], now: [], is: "chart", ...chart });
const looked = (chart: Chart, look: Look): Plot => {
  const done = styled(figureOf(chart), look, false);
  assert(done.is === "chart");
  return drawn(done);
};
const told = (plot: Plot) => plot.hits().map(({ tell }) => {
  const { head, rows } = tell();
  return [head, ...rows.map(({ name, words }) => `${name} ${words}`.trim())].join(", ");
});

test("a point can say more than its two numbers, also where some of them have no place", () => {
  const points = made([{ is: "dots", series: 0, points: [[-1, 2], [3, 4]], said: [[{ name: "cups", value: 2 }], [{ name: "cups", value: 4 }, { name: "Rows", value: { rows: 1 } }]] }]);
  assert.deepEqual(told(drawn(points)), ["One, cups 2", "One, cups 4, Rows 1"]);
  assert.deepEqual(told(looked(points, { across: { scale: "log" } })), ["One, cups 4, Rows 1"]);
  assert.equal(numbersOf(figureOf(points)), "cups,Rows\n2,\n4,1\n");
});

const words = (...words: string[]): Axis => ({ is: "words", name: null, words });
const line = (up: number, ...places: (number | null)[]) => {
  const points = places.flatMap((place, at): [number, number][] => (place === null ? [] : [[at, place]]));
  return { up, points, said: points.map(([, place]) => [{ name: "Place", value: `${place} of 3` }]) };
};
const ranked = made(
  [{ is: "ranks", series: 0, ranks: [line(0, 3, 2, 1)] }, { is: "ranks", series: 1, ranks: [line(1, 1, 1, 3)] }, { is: "ranks", series: 2, ranks: [line(2, 2, null, 2)] }],
  {
    across: words("Jan", "Feb", "Mar"), up: words("Iced", "Tea", "A drink with a name that is far too long for a small card"),
    series: [{ name: "Climbed most", colour: "blue" }, { name: "Fell most", colour: "orange" }, { name: "The rest", colour: "grey" }],
  },
);

test("the lines of a bump chart end beside their names, and are cut where a group is missing", () => {
  const plot = drawn(ranked);
  const lines = plot.shapes.flatMap((shape) => (shape.is === "line" ? [shape.path] : []));
  // The one that climbed is drawn last, so it lies on top.
  const colours = plot.shapes.flatMap((shape) => (shape.is === "line" ? [shape.colour] : []));
  assert.equal(colours.at(-1), "var(--colours-seriesBlue)");
  assert.deepEqual(lines.map((path) => [path.match(/M/g)!.length, path.match(/C/g)?.length ?? 0]), [[2, 0], [1, 2], [1, 2]]);
  const label = (words: string) => plot.labels.find((one) => one.words.startsWith(words))!;
  assert(label("Iced").y === label("1").y && label("Tea").y === label("3").y);
  assert(label("A drink").words.endsWith("…") && label("Iced").isClear && !label("A drink").isClear);
  assert(plot.labels.every(({ x }) => x >= 0 && x <= 330));
  assert.equal(told(plot)[0], "Iced, Jan, Place 3 of 3");
  assert.equal(told(plot).length, 8);
});

test("a group of a bump chart can have its own name and colour, and others can be left out", () => {
  const own = looked(ranked, { colours: { Tea: "teal" }, names: { Tea: "Green tea" }, order: ["Tea", "Iced"], across: { from: "Feb" } });
  assert.deepEqual(told(own), ["Green tea, Feb, Place 1 of 3", "Green tea, Mar, Place 3 of 3", "Iced, Feb, Place 2 of 3", "Iced, Mar, Place 1 of 3"]);
  assert(own.shapes.some((shape) => shape.is === "line" && shape.colour === "var(--colours-seriesTeal)"));
  assert.equal(numbersOf(figureOf(ranked))!.split("\n").slice(0, 3).join("|"), "name,name 2,Place|Iced,Jan,3 of 3|Iced,Feb,2 of 3");
  // Without a name on its axis, the days have none in the box.
  const day = 86_400_000;
  const one = made([{ is: "ranks", series: 0, ranks: [{ up: 0, points: [[0, 1], [day, 1]], said: [[], []] }] }], { across: { is: "time", name: null, is_day: true }, up: words("Iced") });
  assert.deepEqual(told(drawn(one)), ["Iced, 1 January 1970", "Iced, 2 January 1970"]);
});

/** Four rows: what was measured, two parts of it, and bars for what is left. */
const below = made(
  [
    { is: "line", series: 0, points: [[0, 100], [1, 120], [2, 110], [3, 160]] },
    { is: "line", series: 1, points: [[0, null], [1, 115], [2, 125], [3, null]] },
    { is: "line", series: 2, points: [[0, -5], [1, 5], [2, -5], [3, 5]] },
    { is: "bars", series: 3, points: [[1, 0.5]] },
    { is: "bars", series: 4, points: [[2, -10.4]] },
  ],
  { is_below: true, series: ["cups", "Trend", "Each week again", "What is left", "Unusual"].map((name) => ({ name, colour: "blue" })) },
);

test("the parts of a line stand below each other, all at the same scale", () => {
  const plot = drawn(below);
  const lines = plot.shapes.flatMap((shape) => (shape.is === "line" && !shape.colour.includes("grid") ? [shape.path] : []));
  const highOf = (path: string) => {
    const all = [...path.matchAll(/[-\d.]+,([-\d.]+)/g)].map(([, y]) => Number(y));
    return Math.max(...all) - Math.min(...all);
  };
  // The first one goes 60 up and down, the trend 10 and the week 10.
  assert.equal(lines.length, 5);
  assert(Math.abs(highOf(lines[0]!) / highOf(lines[1]!) - 6) < 0.1 && Math.abs(highOf(lines[1]!) - highOf(lines[2]!)) < 0.2);
  const names = ["cups", "Trend", "Each week again", "What is left"].map((name) => plot.labels.find(({ words }) => words === name)!.y);
  assert.deepEqual(names, names.toSorted((a, b) => a - b));
  assert(plot.labels.some(({ words }) => words === "2, -10"));
  assert.equal(hasLegend(below), false);
  assert.deepEqual(told(plot)[2], "2, cups 110, Trend 125, Each week again -5, Unusual -10.4");
  // Where the trend has not begun, nothing is said about it.
  assert.deepEqual(told(plot)[0], "0, cups 100, Each week again -5");
});

test("a part of the rows can be looked at, and very large, equal or missing numbers break nothing", () => {
  assert.deepEqual(told(looked(below, { across: { from: 1, to: 2 }, format: "0.0" })).map((one) => one.split(",")[1]), [" cups 120.0", " cups 110.0"]);
  assert.equal(typeof plotOf({ ...below, marks: [] }, 330, 162), "string");
  const rows = (...values: number[]) => ({ ...below, marks: [0, 1].map((series): Mark => ({ is: "line", series, points: values.map((value, i) => [i, value]) })) });
  for (const chart of [rows(5), rows(5, 5, 5), rows(-1.7e308, 1.7e308), rows(1e-320, 0)]) drawn(chart, 90);
});

const fit = (series: number, rows: number, ...values: number[]): Mark => ({ is: "fit", series, rows, average: values[0]!, values, said: [{ name: "Rows", value: { rows } }] });
const fitting = made([fit(0, 90, 0.9, 0.8, 0.5), fit(1, 9, 0.3, -0.25), { is: "rule", is_upright: true, at: 0.6, name: "Average" }], {
  series: [{ name: "Every day", colour: "blue" }, { name: "A group with a name that is far too long for a small card", colour: "orange" }],
});

test("each row of a group has a thin bar, and what does not fit goes to the left of 0", () => {
  const plot = drawn(fitting);
  assert.equal(hasLegend(fitting), false);
  const [many, few] = plot.shapes.flatMap((shape) => (shape.is === "bars" ? [shape.path] : []));
  const [zero] = plot.shapes.filter(({ is }) => is === "line").slice(1).flatMap((shape) => ("path" in shape ? [Number(/M([\d.]+)/.exec(shape.path)![1])] : []));
  const ends = [...few!.matchAll(/H([\d.]+)/g)].map(([, x]) => Number(x));
  assert(ends[0]! > zero! && ends[1]! < zero! && ends[2] === zero);
  assert.equal(many!.match(/H/g)!.length, 4);
  assert(plot.labels.some(({ words }) => words === "Average 0.60") && plot.labels.some(({ words }) => words === "90 rows"));
  assert(plot.labels.every(({ x }) => x >= 0 && x <= 330));
  assert.deepEqual(told(plot).slice(2, 4), ["Every day, This row 0.5, Rows 90", "A group with a name that is far too long for a small card, This row 0.3, Rows 9"]);
  assert.equal(numbersOf(figureOf(fitting))!.split("\n")[1], "Every day,0.9,,");
});

test("a group that fits can have another name and colour, and can stand alone", () => {
  const own = looked(fitting, { order: ["Every day"], colours: { "Every day": "teal" } });
  assert.equal(told(own).length, 3);
  assert(own.shapes.some((shape) => shape.is === "bars" && shape.colour === "var(--colours-seriesTeal)"));
  drawn(made([fit(0, 1, 0)]), 90);
  // Next to each other, both would read as one number.
  const below = (wide: number) => drawn(fitting, wide).labels.map(({ words }) => words).filter((one) => /^0\.5$|fits well/.test(one));
  assert.deepEqual([below(600), below(200)], [["0.5", "1 fits well"], ["1 fits well"]]);
});

const reasons = made(
  [{ is: "swarms", adds: "adds", value: "was", swarms: [
    { up: 0, points: Array.from({ length: 8 }, (_, i) => ({ adds: 5 + (i % 4) / 100, value: i, strength: i / 7 })) },
    { up: 1, points: [{ adds: -3, value: null, strength: null }, { adds: 0, value: 1, strength: 1 }] },
  ] }],
  { up: words("heat", "A thing with a name that is far too long for a small card") },
);

test("points that would lie on each other stand beside each other, in their own row", () => {
  const plot = drawn(reasons);
  const spots = plot.hits().map(({ at }) => at);
  const row = spots.slice(0, 8);
  // The radius goes from 1.4 to 2.8, and two of them can cover each other a little.
  const gaps = row.flatMap((one, i) => row.slice(0, i).map((other) => Math.hypot(one.x - other.x, one.y - other.y)));
  assert(Math.min(...gaps) > 2 * halfOf(0) * 0.88, String(Math.min(...gaps)));
  assert(Math.max(...row.map(({ y }) => y)) < Math.min(...spots.slice(8).map(({ y }) => y)));
  assert.deepEqual(drawn(reasons).hits().map(({ at }) => at), spots);
  assert(plot.labels.some(({ words }) => words === "+4") && plot.labels.some(({ words }) => words === "0"));
  assert.deepEqual(told(plot).slice(-2), ["A thing with a name that is far too long for a small card, adds -3, was none", "A thing with a name that is far too long for a small card, adds 0, was 1"]);
  assert.equal(numbersOf(figureOf(reasons))!.split("\n")[1], "heat,5,0");
});

test("a low value is small and orange, and a high one large and blue", () => {
  assert(halfOf(0) < halfOf(null) && halfOf(null) < halfOf(1));
  const [red, , blue] = [1, 3, 5].map((at) => Number.parseInt(paintOf(0).slice(at, at + 2), 16));
  const [red2, , blue2] = [1, 3, 5].map((at) => Number.parseInt(paintOf(1).slice(at, at + 2), 16));
  assert(red! > blue! && blue2! > red2!);
  assert.equal(paintOf(null), paintOf(0.5));
  const own = looked(reasons, { names: { heat: "Heat", adds: "cups" }, order: ["heat"], format: "0.0" });
  assert.equal(told(own)[0], "Heat, cups +5.0, was 0");
  drawn(made([{ is: "swarms", adds: "a", value: "b", swarms: [{ up: 0, points: [{ adds: 0, value: 1, strength: 0.5 }] }] }], { up: words("x") }), 90);
});

/** Three times and three pitches: 0, 10 and 20. The middle one is the loudest, and then the highest. */
const field = { is: "field", from: 0, wide: 1, columns: 3, low: -5, high: 10, rows: 3, quieter: [20, 0, 20, 20, 3, 7, 20, 9, 5], quietest: 20, unit: "hertz" } as const;
const sound = made([{ ...field, quieter: [...field.quieter] }], { across: { ...NUMBER, name: "second" } as Axis, up: { ...NUMBER, from: 0, to: 20 } as Axis });

test("a spectrogram has the low pitches at the bottom, and a stronger colour where it is louder", () => {
  const plot = drawn(sound);
  const shape = plot.shapes[0]!;
  assert(shape.is === "field");
  assert.equal(shape.fills.length, 9);
  assert.equal(shape.fills[1], amountOf("main", 1).fill);
  assert.equal(shape.fills[0], amountOf("main", 0).fill);
  assert(shape.up.every((y, i) => i === 0 || y < shape.up[i - 1]!) && shape.up[0] === plot.bottom && shape.up[3] === plot.top);
  // The arrow keys go along the loudest ones first.
  assert.deepEqual(told(plot).slice(0, 4), [
    "second 0.5, Pitch 10 hertz, Quieter by 0 dB", "second 1.5, Pitch 10 hertz, Quieter by 3 dB",
    "second 2.5, Pitch 20 hertz, Quieter by 5 dB", "second 0.5, Pitch 0 hertz, Quieter by at least 20 dB",
  ]);
  const awake = wake(plot);
  assert.equal(awake.hits[awake.find(1, plot.bottom - 1)!]!.tell().rows[0]!.words, "0 hertz");
  assert.equal(awake.find(plot.right + 5, 50), null);
  assert.equal(numbersOf(figureOf(sound))!.split("\n").slice(0, 3).join("|"), "second,hertz,decibels|0.5,0,-20|0.5,10,0");
});

test("each time of a short sound has a name of its own", () => {
  const short = made([{ ...field, wide: 160, quieter: [...field.quieter] }], { across: { is: "time", is_day: false } as Axis, up: { ...NUMBER, from: 0, to: 20 } as Axis });
  const heads = told(drawn(short)).slice(0, 3).map((one) => one.split(", Pitch")[0]);
  assert.deepEqual(heads, ["1 January 1970, 00:00:00.08", "1 January 1970, 00:00:00.24", "1 January 1970, 00:00:00.4"]);
});

test("a part of a spectrogram can be looked at more closely", () => {
  const plot = drawn(sound);
  const part = plot.partOf!(plot.right / 2, plot.right)!;
  assert.equal(part.from, 1.5);
  assert.deepEqual(told(drawn(closerTo(sound, part))).map((one) => one.slice(0, 10)).slice(0, 2), ["second 1.5", "second 2.5"]);
  assert.equal(plot.partOf!(0, plot.right), null);
  assert.deepEqual(told(looked(sound, { across: { from: 2 } })).length, 3);
});

/** Three by three places with one hill in the middle. */
const hill = made([{
  is: "hills", across: [0, 1, 2], up: [10, 20, 30], values: [0, 0, null, 0, 4, 0, 0, 0, 0], top: 4,
  ground: [[[0, 10], [1, 10], [1, 20], [2, 20], [2, 30], [0, 30]]],
  hills: [{ level: 2, edges: [[[0.5, 20], [1, 15], [1.5, 20], [1, 25]]], lines: [[[0.5, 20], [1, 15], [1.5, 20], [1, 25], [0.5, 20]]] }],
  ramp: { from: 2, to: 2, name: "points" },
}], { across: { ...NUMBER, name: "heat" } as Axis, up: { ...NUMBER, name: "seconds" } as Axis });

test("a map has a stronger colour for higher ground, a dot on top and its number", () => {
  const plot = drawn(hill);
  const [ground, higher] = plot.shapes.flatMap((shape) => (shape.is === "bars" ? [shape] : []));
  assert.notEqual(ground!.colour, higher!.colour);
  assert(plot.labels.some(({ words, ink }) => words === "4" && ink !== undefined));
  assert.deepEqual(told(plot).slice(0, 3), ["heat 0, seconds 10, points 0", "heat 1, seconds 10, points 0", "heat 0, seconds 20, points 0"]);
  assert.equal(told(plot).length, 8);
  assert.equal(plot.hits()[3]!.at.x, plot.right / 2);
  assert.equal(numbersOf(figureOf(hill))!.split("\n").slice(0, 2).join("|"), "heat,seconds,points|0,10,0");
});

test("the numbers of the lines on a map stand on one colour, where they can be read", () => {
  // Rings around one place, from calm ground to the strongest colour.
  const levels = [1, 2, 3, 4, 5];
  const rings = levels.map((level) => {
    const [x, y] = [3 - level / 2, 30 - level * 5];
    return { level, ring: [[3 - x, 30], [3, 30 - y], [3 + x, 30], [3, 30 + y], [3 - x, 30]] as [number, number][] };
  });
  const map = made([{
    is: "hills", across: [0, 3, 6], up: [0, 30, 60], values: [0, 0, 0, 0, 6, 0, 0, 0, 0], top: 4,
    ground: [[[0, 0], [6, 0], [6, 60], [0, 60]]],
    hills: rings.map(({ level, ring }) => ({ level, edges: [ring], lines: [ring] })),
    ramp: { from: 1, to: 5, name: "points" },
  }]);
  const before = theme.colours;
  try {
    for (const [side, { colours }] of Object.entries(themes)) {
      theme.colours = colours;
      for (const colour of [undefined, "teal", "grey", "#ffff00", "#101010"] as const) {
        const plot = colour ? looked(map, { amounts: { colour } }) : drawn(map, 900);
        const fills = plot.shapes.flatMap((shape) => (shape.is === "bars" ? [shape.colour] : []));
        const numbers = plot.labels.filter(({ words, ink }) => ink !== undefined && words !== "6");
        assert(numbers.length >= 2, `${side}, ${colour}: ${numbers.length}`);
        // First the ground, then what is over each line, and then what is below each number.
        assert.equal(fills.length, 1 + levels.length + numbers.length);
        numbers.forEach(({ words, ink }, i) => {
          const under = fills[1 + levels.length + i]!;
          assert.equal(under, fills[Number(words)], `${side}, ${colour}: ${words}`);
          const is = contrast(read(ink!), read(under));
          assert(is >= 4.5, `${side}, ${colour}: ${words} has ${is.toFixed(2)}`);
        });
      }
    }
  } finally {
    theme.colours = before;
  }
});

test("a map can have other names, ends and colours", () => {
  const own = looked(hill, { names: { heat: "Heat", points: "Taste" }, across: { from: 1 }, up: { from: 20, name: "Time" }, amounts: { colour: "teal" }, format: "0.0" });
  assert.deepEqual(told(own), ["Heat 1, Time 20, Taste 4.0", "Heat 2, Time 20, Taste 0.0", "Heat 1, Time 30, Taste 0.0", "Heat 2, Time 30, Taste 0.0"]);
  const colourOf = (plot: Plot) => plot.shapes.flatMap((shape) => (shape.is === "bars" ? [shape.colour] : []))[1];
  assert.notEqual(colourOf(own), colourOf(drawn(hill)));
  drawn(hill, 90);
});
