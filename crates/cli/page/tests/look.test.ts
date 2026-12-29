// What somebody can change about the look of a chart (D54).

import assert from "node:assert/strict";
import { test } from "node:test";
import { amountIn, inkOn } from "../src/parts/chart/colours.ts";
import type { Axis, Chart, Figure, Mark } from "../src/parts/chart/figure.ts";
import { numberFormat, timeFormat } from "../src/parts/chart/format.ts";
import { styled, type Look } from "../src/parts/chart/look.ts";
import { plotOf, type Plot } from "../src/parts/chart/plot.ts";
import { placeWords } from "../src/parts/chart/words.ts";

const DAY = 86_400_000;
const DAYS = ["Mon", "Tue", "Sat"];
const number: Axis = { name: null, is: "number", from: null, to: null, is_whole: false };
const figure = (chart: Partial<Chart> & { marks: Mark[] }): Figure => ({
  about: "minutes", left_out: [], now: [{ name: "all", value: 3 }], is: "chart",
  across: { name: "day", is: "words", words: DAYS }, up: number, series: [{ name: "minutes", colour: "blue" }], ...chart,
});
const bars = figure({ marks: [{ is: "bars", series: 0, points: [[0, 3], [1, 4], [2, 6]], rows: [30, 40, 60] }] });
const TWO = [{ name: "Tea", colour: "blue" }, { name: "Coffee", colour: "orange" }];
const two = figure({
  series: TWO,
  marks: [
    { is: "bars", series: 0, points: [[0, 1], [1, 2], [2, 3]] },
    { is: "bars", series: 1, points: [[0, 4], [1, 5], [2, 6]] },
  ],
});
const line = figure({
  across: { name: "day", is: "time", is_day: true }, series: TWO,
  marks: TWO.map((_, series): Mark => ({ is: "line", series, points: [[0, 1 + series], [DAY, 10], [2 * DAY, 100], [3 * DAY, 1000]] })),
});

const looked = (figure: Figure, look: Look, isShared = false) => {
  const done = styled(figure, look, isShared);
  assert(done.is === "chart");
  return done;
};
const drawn = (figure: Figure, look: Look): Plot => {
  const plot = plotOf(looked(figure, look), 338, 162);
  assert(typeof plot !== "string", String(plot));
  return plot;
};
const words = ({ labels }: Plot) => labels.map(({ words }) => words);
const told = (plot: Plot) => plot.hits().map(({ tell }) => {
  const { head, rows } = tell();
  return [head, ...rows.map(({ name, words }) => `${name} ${words}`)].join(", ");
});
const kinds = ({ shapes }: Plot) => shapes.map(({ is }) => is);
const colours = ({ shapes }: Plot) => shapes.map((shape) => ("colour" in shape ? shape.colour : null));

test("numbers and days are written as somebody wants them", () => {
  for (const [format, value, words] of [
    ["0.0", 5.25, "5.3"], ["0", 5.25, "5"], ["$0,0", 1234.5, "$1,235"], ["$0,0.00", -1234.5, "-$1,234.50"],
    ["0%", 0.256, "26%"], ["0.0%", 0.256, "25.6%"], ["0.0 kg", 3, "3.0 kg"], ["0.", 3, "3."], ["0", -0.2, "0"],
  ] as const) assert.equal(numberFormat(format)(value), words, format);
  const time = Date.UTC(2026, 0, 5, 15, 7, 9);
  for (const [format, words] of [
    ["%d %b", "05 Jan"], ["%-d %B %Y", "5 January 2026"], ["%a %H:%M", "Mon 15:07"], ["%A %-I %p", "Monday 3 PM"],
    ["%y-%m-%d", "26-01-05"], ["%j%%", "005%"],
  ] as const) assert.equal(timeFormat(format)(time), words, format);
});

test("a colour is for a group, or for one bar if there is one group", () => {
  assert.deepEqual(colours(drawn(two, { colours: { Coffee: "#c58af9" } })), ["var(--colours-seriesBlue)", "#c58af9"]);
  const one = drawn(bars, { colours: { Sat: "orange" } });
  assert.deepEqual(colours(one), ["var(--colours-seriesBlue)", "var(--colours-seriesOrange)"]);
  assert.equal(one.hits()[2]!.tell().rows[0]!.colour, "var(--colours-seriesOrange)");
  assert.deepEqual(looked(bars, { colours: { Sta: "red" } }).left_out, ["nothing here is called “Sta”, only “Mon”, “Tue” and “Sat”"]);
  assert.deepEqual(looked(bars, { colours: { Sta: "red" } }, true).left_out, []);
});

test("the order says which groups there are, and everything goes with them", () => {
  const some = drawn(bars, { order: ["Sat", "Mon"] });
  assert.deepEqual(told(some), ["Sat, minutes 6, Rows 60", "Mon, minutes 3, Rows 30"]);
  const less = looked(bars, { order: ["Sat", "Mon"] });
  assert.deepEqual([less.now, less.left_out], [[], ["only some are shown"]]);
  const all = looked(bars, { order: ["Sat", "Mon", "Tue"] });
  assert.deepEqual([all.now.length, all.left_out], [1, []]);
  assert.deepEqual(told(drawn(two, { order: ["Coffee", "Tea"] }))[0], "Mon, Coffee 4, Tea 1");
  assert.deepEqual(told(drawn(two, { order: ["Coffee"] }))[0], "Mon, Coffee 4");
  assert.deepEqual(told(drawn(bars, { across: { from: "Tue" } })).length, 2);
});

test("other names are in the legend, below the chart and in the box", () => {
  const plot = drawn(two, { names: { Tea: "Any tea", Mon: "Monday" }, colours: { Tea: "teal" } });
  assert.equal(told(plot)[0], "Monday, Any tea 1, Coffee 4");
  assert.equal(colours(plot)[0], "var(--colours-seriesTeal)");
});

test("other names are in the last line too, and for a column with what is taken of it", () => {
  const names = { false: "kept", minutes: "waiting time", low: "lowest", high: "highest" };
  const now = [{ name: "false", value: 3 }, { name: "median minutes", value: "false" }, { name: "low to high", value: { from: 1, to: 2 } }, { name: "minutes to go", value: 4 }];
  const figure = looked({ ...bars, up: { ...looked(bars, {}).up, name: "average minutes" }, now } as Figure, { names });
  assert(figure.is === "chart");
  assert.deepEqual(figure.now, [
    { name: "kept", value: 3 }, { name: "median waiting time", value: "kept" }, { name: "lowest to highest", value: { from: 1, to: 2 } }, { name: "minutes to go", value: 4 },
  ]);
  assert.equal(figure.up.name, "average waiting time");
  assert.deepEqual(figure.left_out, []);
});

test("other names leave groups alone that only sound like a column", () => {
  const places = figure({ across: { name: "place", is: "words", words: ["largest city", "low to high", "city"] }, series: [{ name: "average city", colour: "blue" }], marks: bars.is === "chart" ? bars.marks : [] });
  const plot = drawn(places, { names: { city: "Town", low: "lowest", high: "highest" } });
  assert.deepEqual(told(plot).map((one) => one.split(",")[0]), ["largest city", "low to high", "Town"]);
  assert(told(plot)[0]!.includes("average Town 3"), told(plot)[0]);
  const groups = drawn({ ...two, series: [{ name: "largest city", colour: "blue" }, { name: "city", colour: "orange" }], now: [{ name: "largest city", value: 3 }] } as Figure, { names: { city: "Town" } });
  assert.equal(told(groups)[0], "Mon, largest city 1, Town 4");
});

/** Where the words of a row begin and end, from left to right. */
const spans = ({ labels, height }: Plot, y = height - 4) => labels.filter((one) => one.y === y).map(({ x, words, anchor }) => {
  const wide = words.length * 6.6;
  const from = anchor === "end" ? x - wide : anchor === "middle" ? x - wide / 2 : x;
  return { words, from, to: from + wide };
}).sort((a, b) => a.from - b.from);
const areApart = (plot: Plot, y?: number) => {
  const all = spans(plot, y);
  assert(all.length > 1, JSON.stringify(plot.labels));
  all.forEach(({ from, to, words }, i) => {
    assert(from >= -0.01 && to <= plot.width + 0.01, `${words} ends outside: ${JSON.stringify(all)}`);
    assert(i === 0 || from >= all[i - 1]!.to, `${words} covers the one before: ${JSON.stringify(all)}`);
  });
};

test("what stands below a chart is inside of it and apart", () => {
  const dots = figure({ across: number, marks: [{ is: "dots", series: 0, points: [[0, 1], [5, 1], [7, 2], [9, 3]] }] });
  areApart(drawn(dots, { across: { scale: "log" } }));
  for (let many = 24; many <= 200; many += 1) {
    const years = Array.from({ length: many }, (_, i) => String(1950 + i));
    areApart(drawn(figure({ across: { name: "year", is: "words", words: years }, marks: [{ is: "bars", series: 0, points: years.map((_, at) => [at, at]) }] }), {}));
  }
  for (let many = 2; many <= 30; many += 1) {
    const [columns, rows] = [Array.from({ length: many }, (_, i) => `Something long${i}`), ["a", "b"]];
    const cells = rows.flatMap((row, up) => columns.map((column, across) => ({ across, up, tone: "main" as const, strength: 0.5, words: [1], name: `${row}, ${column}`, said: [] })));
    for (const wide of [180, 250, 338, 600]) {
      const plot = plotOf(looked(figure({ across: { name: null, is: "words", words: columns }, up: { name: null, is: "words", words: rows }, marks: [{ is: "cells", cells }] }), {}), wide, 162);
      assert(typeof plot !== "string");
      const y = Math.max(...plot.labels.map((one) => one.y));
      if (plot.labels.filter((one) => one.y === y).length > 1) areApart(plot, y);
    }
  }
});

test("of many numbers below a chart, every second one or fewer stand there", () => {
  const hours = Array.from({ length: 24 }, (_, hour) => String(hour));
  const day = figure({ across: { name: "hour", is: "words", words: hours }, marks: [{ is: "bars", series: 0, points: hours.map((_, at) => [at, at]) }] });
  assert.deepEqual(words(drawn(day, {})).filter((word) => hours.includes(word)).slice(-8), ["0", "3", "6", "9", "12", "15", "18", "21"]);
  // Of names, only the ends do, because nobody could guess what is between them.
  const names = hours.map((hour) => `Building ${hour}`);
  assert.equal(words(drawn({ ...day, across: { name: "hour", is: "words", words: names } } as Figure, {})).filter((word) => word.startsWith("Buil")).length, 2);
});

test("the scale ends where somebody wants it, and nothing is drawn outside", () => {
  const plot = drawn(bars, { up: { to: 8, name: "minutes" } });
  assert.deepEqual(words(plot).slice(0, 4), ["0", "4", "8", "minutes"]);
  assert.equal(plot.top, plot.lines.at(-1));
  const low = drawn(bars, { up: { to: 5 } });
  assert(low.window && low.window.y >= low.top - 1);
  assert.deepEqual(words(drawn(bars, { up: { ticks: [0, 3, 6] } })).slice(0, 3), ["0", "3", "6"]);
  const days = drawn(line, { across: { from: "1970-01-02", to: "1970-01-03", format: "%d.%m." } });
  assert.deepEqual([told(days).length, words(days).slice(-2)], [2, ["02.01.", "03.01."]]);
  assert.equal(plotOf(looked(line, { across: { from: "1999-01-01" } }), 300, 150), "There is nothing between these two ends.");
});

test("on a scale of tens, each step is as large as the others", () => {
  const plot = drawn(line, { up: { scale: "log" } });
  assert.deepEqual(words(plot).slice(0, 4), ["1", "10", "100", "1,000"]);
  const [one, two, three] = plot.lines as [number, number, number];
  assert(Math.abs(one - two - (two - three)) < 0.01);
  const withZero = figure({ marks: [{ is: "bars", series: 0, points: [[0, 0], [1, 5], [2, 50]] }] });
  assert.deepEqual(looked(withZero, { up: { scale: "log" } }).left_out, ["1 value not above 0 left out"]);
  assert.equal(drawn(withZero, { up: { scale: "log" } }).lines.length, 3);
  for (const [to, ticks] of [[100, ["0", "50", "100"]], [0.3, ["0", "0.1", "0.2", "0.3"]], [7, ["0", "2", "4", "6"]]] as const) {
    assert.deepEqual(words(drawn(bars, { up: { to } })).slice(0, ticks.length), ticks);
  }
  // One step alone has a few between.
  assert.deepEqual(words(drawn(bars, { up: { scale: "log" } })).slice(0, 4), ["1", "2", "5", "10"]);
});

test("a percentage on an axis is written as one, whatever its format is", () => {
  const shares = { ...two, bars: "shares" } as Figure;
  assert.deepEqual(words(drawn(shares, { up: { format: "0%" } })).slice(0, 3), ["0%", "50%", "100%"]);
  assert.deepEqual(words(drawn(shares, { up: { format: "0.0" } })).slice(0, 3), ["0.0", "50.0", "100.0"]);
  const curve = (percent: "up" | "both") => figure({
    percent, across: number, marks: [{ is: "line", series: 0, points: [[0, 0], [40, 60], [100, 100]] }],
  });
  const both = drawn(curve("both"), { up: { format: "0%" }, across: { format: "0%" } });
  assert.deepEqual(words(both).slice(0, 3), ["0%", "50%", "100%"]);
  assert(words(both).slice(3).every((word) => /^\d\d?0?%$/.test(word) && Number.parseInt(word) <= 100), words(both).join());
  assert.equal(told(both)[1], "40%, minutes 60%");
  assert.equal(told(drawn(curve("up"), { format: "0.0%" }))[1], "40, minutes 60.0%");
  // What else a point has is no percentage.
  const hits = figure({ percent: "both", across: number, series: TWO.slice(0, 1), marks: [{ is: "line", series: 0, points: [[10, 50], [90, 100]], said: [0.8, 0.4].map((value) => [{ name: "Score from", value }]) }] });
  assert.deepEqual(told(drawn(hits, { format: "0%" })).map((one) => one.split(", ").at(-1)), ["Score from 80%", "Score from 40%"]);
  const corner = figure({ percent: "up", across: number, marks: [{ is: "line", series: 0, points: [[0, 0], [9, 100]] }, { is: "corner", series: 0, at: 4, up: 90, name: "9 of 10 within" }] });
  assert(words(drawn(corner, { up: { format: "0%" } })).includes("9 of 10 within 4"));
  assert(words(drawn(corner, { up: { format: "0%" }, across: { format: "0.0 min" } })).includes("9 of 10 within 4.0 min"));
  const split = figure({ percent: "up", is_split: true, across: number, series: TWO, marks: [{ is: "line", series: 0, points: [[0, 20], [1, 50]] }, { is: "line", series: 1, points: [[0, 10], [1, 30]] }] });
  assert(drawn(split, { up: { format: "0%" } }).says!.startsWith("each from 0% to 60%"), drawn(split, { up: { format: "0%" } }).says);
});

test("each point asks for its own row, also if some before it are left out", () => {
  const strip = figure({ marks: [{ is: "dots", series: 0, points: [[0, 0], [0.1, 5], [1, 7], [2, 9]], names: ["a", "b", "c", "d"] }] });
  const plot = drawn(strip, { order: ["Tue", "Mon"], up: { scale: "log" } });
  assert.deepEqual(plot.hits().map(({ tell, row }) => [tell().head, row]), [["c", [1, 7]], ["b", [0.1, 5]]]);
});

test("a scale of tens stays one, also with a point at 0 or an end that it never comes to", () => {
  const isTens = (plot: Plot, xs: number[]) => {
    const [a, b, c] = xs as [number, number, number];
    assert(b !== a && Math.abs(b - a - (c - b)) < 0.2, `${xs} of ${words(plot)}`);
  };
  const curve = (points: [number, number][]) => figure({ across: number, marks: [
    { is: "area", series: 0, points: points.map(([at, value]) => [at, value - 1, value + 1]), is_guide: true },
    { is: "line", series: 0, points, rows: points.map((_, i) => i) },
  ] });
  const across = curve([[0, 5], [1, 5], [10, 6], [100, 7]]);
  for (const look of [{ scale: "log" }, { scale: "log", from: 0 }, { scale: "log", from: -5 }] as const) {
    const plot = drawn(across, { across: look });
    assert.deepEqual(told(plot).map((one) => one.split(",")[0]), ["1", "10", "100"]);
    assert.equal(told(plot)[0], "1, minutes 5, Rows 1");
    isTens(plot, plot.hits().map(({ at }) => at.x));
    assert.deepEqual(looked(across, { across: look }).left_out, ["1 value not above 0 left out"]);
  }
  for (const from of [0, -5]) {
    const plot = drawn(line, { up: { scale: "log", from } });
    assert.deepEqual(words(plot).slice(0, 4), ["1", "10", "100", "1,000"]);
    isTens(plot, plot.lines);
  }
  assert.deepEqual(words(drawn(line, { up: { scale: "log", to: 0 } })).slice(0, 4), ["1", "10", "100", "1,000"]);
  // The first bar goes down to 0, where the scale never comes to, so it begins with the chart.
  const bins = [[-1, 0], [0, 1], [1, 10], [10, 100], [100, 1000]].map(([from, to]) => ({ from: from!, to: to!, value: 3, said: [] }));
  const many = figure({ across: number, marks: [{ is: "bins", series: 0, bins }] });
  const plot = drawn(many, { across: { scale: "log" } });
  isTens(plot, plot.hits().map(({ at }) => at.x));
  assert.deepEqual(told(plot).map((one) => one.split(",")[0]), ["0 to 1", "1 to 10", "10 to 100", "100 to 1000"]);
  assert.deepEqual(looked(many, { across: { scale: "log" } }).left_out, ["1 bar not above 0 left out"]);
});

test("small numbers from left to right read as those that go up", () => {
  const cloud = (size: number) => figure({ across: number, marks: [{ is: "dots", series: 0, points: [[0, 0], [1, 1], [2, 2.3], [3, 3]].map(([at, value]) => [at! * size, value! * size]) }] });
  const tiny = drawn(cloud(1e-8), {});
  assert.deepEqual(words(tiny), ["0", "1.0e-8", "2.0e-8", "3.0e-8", "0", "1.0e-8", "2.0e-8", "3.0e-8"]);
  assert.equal(told(tiny)[2], "2.00e-8, minutes 2.30e-8");
  assert.deepEqual(words(drawn(cloud(2.5e-7), {})).slice(4).length, new Set(words(drawn(cloud(2.5e-7), {})).slice(4)).size);
  assert.deepEqual(words(drawn(cloud(0.1), {})).slice(4), ["0", "0.1", "0.2", "0.3"]);
  const years = figure({ across: number, marks: [{ is: "dots", series: 0, points: [[2020, 1], [2026, 2]] }] });
  assert(words(drawn(years, {})).includes("2024"));
  const part = figure({ percent: "both", across: number, marks: [{ is: "line", series: 0, points: [[0, 0], [0.5, 60]] }] });
  assert(words(drawn(part, {})).includes("0.2%"), words(drawn(part, {})).join());
  assert.equal(placeWords(1.234e-5), "0.0000123");
});

test("lines, areas and notes stand where they were put", () => {
  const plot = drawn(bars, {
    lines: [{ at: 5, name: "goal", colour: "yellow" }, { across: "Sat" }],
    areas: [{ from: 1, to: 2, name: "calm" }, { across: ["Mon", "Tue"], colour: "teal" }],
    notes: [{ across: "Sat", up: 6, text: "rain" }],
  });
  assert.deepEqual(kinds(plot), ["zone", "zone", "bars", "rule", "rule"]);
  assert.deepEqual(colours(plot).slice(1, 4), ["var(--colours-seriesTeal)", "var(--colours-seriesBlue)", "var(--colours-note)"]);
  for (const word of ["goal", "calm", "rain"]) assert(words(plot).includes(word), word);
  assert.deepEqual(looked(bars, { lines: [{ across: "Fri" }] }).left_out, ["nothing here is called “Fri”, only “Mon”, “Tue” and “Sat”"]);
});

test("the value stands on each bar, in a colour that can be read", () => {
  const plot = drawn(bars, { values: true, format: "0.0", colours: { Sat: "#ffffff" } });
  const on = plot.labels.filter(({ ink }) => ink !== undefined);
  assert.deepEqual(on.map(({ words }) => words), ["3.0", "4.0", "6.0"]);
  assert.equal(on[2]!.ink, inkOn("#ffffff"));
  assert.notEqual(inkOn("#000000"), inkOn("#ffffff"));
  // A flat one has it above.
  const flat = drawn(figure({ marks: [{ is: "bars", series: 0, points: [[0, 0.1], [1, 60]] }] }), { values: true });
  assert.deepEqual(flat.labels.filter(({ words }) => words === "0.1").map(({ isClear }) => isClear), [true]);
});

test("lines have their dashes, marks and thickness", () => {
  const plot = drawn(line, { thick: 3, dashes: ["Coffee"], marks: { Tea: "square", Coffee: "ring" }, opacity: 0.5, grid: false });
  assert.deepEqual(kinds(plot), ["line", "signs", "dashes", "hollow"]);
  assert(plot.shapes.every((shape) => shape.is === "signs" || shape.is === "hollow" || ("thick" in shape && shape.thick === 3)));
  assert.deepEqual([plot.lines, plot.opacity], [[], 0.5]);
  assert.equal(looked(bars, { height: 240 }).finish?.height, 240);
  assert.equal(drawn(bars, { height: 240 }).height, 240);
});

test("amounts have other colours, on one side or on both sides of a middle", () => {
  const ramp = { from: -10, to: 10 };
  const both = (value: number) => amountIn(ramp, { middle: 0 }, value).fill;
  assert.equal(amountIn(ramp, { colour: "teal" }, 2).fill, "#1f9e8f");
  assert.notEqual(both(5), both(-5));
  assert.equal(amountIn(ramp, { middle: 0 }, 6).fill, "#3987e5");
  assert.equal(amountIn(ramp, { middle: 0 }, -6).fill, "#e8794c");
  const map = figure({
    up: { name: null, is: "words", words: ["Tea"] }, series: [],
    marks: [{
      is: "cells", ramp: { from: 0, to: 4, name: "cups" },
      cells: DAYS.map((day, across) => ({ across, up: 0, tone: "main", strength: across / 2, words: [], name: `Tea, ${day}`, said: [{ name: "cups", value: across * 2 }] })),
    }],
  });
  const plot = drawn(map, { amounts: { colour: "teal", to: 8 }, values: true, format: "0.0", names: { Tea: "Any tea", Sat: "Saturday" } });
  assert.deepEqual(plot.shapes.map((shape) => (shape.is === "cell" ? shape.words : [])), [["0.0"], ["2.0"], ["4.0"]]);
  assert.equal(told(plot)[2], "Any tea, Saturday, cups 4.0");
  const [first] = looked(map, { amounts: { to: 8 } }).marks;
  assert(first?.is === "cells" && first.ramp?.to === 8 && first.cells[2]!.amount === 4);
});
