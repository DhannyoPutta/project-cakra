// The parts that compare, take apart or list: where their marks stand and what they say.

import assert from "node:assert/strict";
import { test } from "node:test";
import { cssOf } from "../src/parts/chart/colours.ts";
import type { Axis, Chart, Figure, Mark, Said, Sheet } from "../src/parts/chart/figure.ts";
import { styled } from "../src/parts/chart/look.ts";
import { plotOf, type Plot } from "../src/parts/chart/plot.ts";
import { wake } from "../src/parts/chart/pointer.ts";
import { keysOf, paintsOf, tellOf } from "../src/parts/chart/sheet.ts";

const words = (...all: string[]): Axis => ({ is: "words", name: null, words: all });
const NUMBER: Axis = { is: "number", name: null, from: null, to: null, is_whole: false };
const said = (name: string, value: Said["value"]): Said => ({ name, value });
const chartOf = (chart: Partial<Chart>, ...marks: Mark[]): Chart => ({
  across: NUMBER, up: NUMBER, series: [{ name: "cups", colour: "blue" }], marks, ...chart,
});
const drawn = (chart: Chart, width = 300, height = 150): Plot => {
  const plot = plotOf(chart, width, height);
  assert(typeof plot !== "string", String(plot));
  return plot;
};
const told = (plot: Plot) => plot.hits().map(({ tell }) => {
  const { head, rows } = tell();
  return [head, ...rows.map(({ name, words }) => `${name} ${words}`)].join(", ");
});
const at = (plot: Plot, x: number, y: number) => {
  const hit = wake(plot).find(x, y);
  return hit === null ? null : told(plot)[hit];
};
const labels = ({ labels }: Plot) => labels.map(({ words }) => words);
const paths = ({ shapes }: Plot) => shapes.flatMap((shape) => ("path" in shape ? [shape.path] : []));
const isWhole = (plot: Plot) => assert(!paths(plot).some((path) => path.includes("NaN")), paths(plot).join("\n"));

test("a dot stands where its bar would end", () => {
  const lengths = [{ up: 0, value: 20, said: [said("cups", 20)] }, { up: 1, value: -10, said: [said("cups", -10)] }];
  const up = words("Tea", "Milk");
  const [bars, dots] = (["lengths", "drops"] as const).map((is) => drawn(chartOf({ up }, { is, series: 0, lengths }))) as [Plot, Plot];
  assert.deepEqual(told(dots), told(bars));
  assert.deepEqual(told(dots), ["Tea, cups 20", "Milk, cups -10"]);
  assert.deepEqual(labels(dots), ["Tea", "Milk", "20", "-10"]);
  isWhole(dots);
});

test("the line between before and after is orange where it got less", () => {
  const pairs = [[20, 30], [25, 18], [22, 22]].map(([before, after], up) => ({ up, before: before!, after: after!, said: [said("Before", before!)] }));
  const series: Chart["series"] = [{ name: "Before", colour: "grey" }, { name: "After", colour: "blue" }];
  const plot = drawn(chartOf({ up: words("a", "b", "c"), series }, { is: "moves", moves: pairs }));
  const lines = plot.shapes.filter(({ is }) => is === "line");
  assert.deepEqual(lines.map((shape) => ("path" in shape ? shape.path.split("M").length - 1 : 0)), [1, 1]);
  assert(lines[1]!.is === "line" && lines[1]!.colour === cssOf("orange"));
  assert.deepEqual(told(plot), ["a, Before 20", "b, Before 25", "c, Before 22"]);
  // One value has no scale, but a place.
  isWhole(drawn(chartOf({ up: words("a"), series }, { is: "moves", moves: [{ up: 0, before: 5, after: 5, said: [] }] })));
});

const FALLS: Mark = {
  is: "falls",
  falls: [
    { series: 2, at: 0, from: 0, to: 100, said: [said("euros", 100)] },
    { series: 0, at: 1, from: 100, to: 140, said: [said("More", 40)] },
    { series: 1, at: 2, from: 140, to: 110, said: [said("Less", 30)] },
  ],
};
const FALLING: Partial<Chart> = {
  series: [{ name: "More", colour: "blue" }, { name: "Less", colour: "orange" }, { name: "Whole", colour: "grey" }],
};

test("a waterfall says how much each step changes", () => {
  const plot = drawn(chartOf({ ...FALLING, across: words("Start", "Coffee", "Rent") }, FALLS));
  assert.deepEqual(labels(plot).slice(-6), ["Start", "Coffee", "Rent", "100", "+40", "-30"]);
  assert.deepEqual(told(plot), ["Start, euros 100", "Coffee, More 40", "Rent, Less 30"]);
  // The second one begins where the first one ended.
  const [first, second, third] = plot.hits().map(({ chosen }) => (chosen.is === "box" ? chosen.box : null));
  assert.equal(second!.y + second!.high, first!.y);
  assert.equal(third!.y, second!.y);
});

test("long names below a waterfall stand in two rows, and many are left out", () => {
  const long = drawn(chartOf({ ...FALLING, across: words("Last year in all", "Coffee and tea", "Rent of the shop") }, FALLS));
  const names = long.labels.filter(({ y }) => y > long.bottom + 10);
  assert.equal(new Set(names.map(({ y }) => y)).size, 2);
  assert(names.every(({ y }) => y <= long.height));
  const many = Array.from({ length: 30 }, (_, at) => ({ series: 0, at, from: at, to: at + 1, said: [] }));
  const all = drawn(chartOf({ ...FALLING, across: words(...many.map(({ at }) => `Step number ${at}`)) }, { is: "falls", falls: many }));
  assert(all.labels.filter(({ y }) => y > all.bottom + 10).length < 10);
  // Not only the small ones have a number.
  assert(!labels(all).includes("+1"));
});

const slices = (...values: number[]): Mark => ({
  is: "slices", all: values.reduce((sum, one) => sum + one, 0), name: "cups",
  slices: values.map((value, series) => ({ series, value, said: [said("cups", value)] })),
});
const SLICED: Partial<Chart> = { series: [{ name: "Coffee", colour: "blue" }, { name: "Tea", colour: "orange" }, { name: "Other", colour: "grey" }] };

test("a ring answers on each part and beside each name", () => {
  const plot = drawn(chartOf(SLICED, slices(50, 25, 25)));
  assert.deepEqual(labels(plot), ["100", "cups", "Coffee", "50%", "Tea", "25%", "Other", "25%"]);
  const [x, y] = [plot.labels[0]!.x, plot.height / 2];
  const r = 50;
  // It begins at the top and goes like a clock: the first half is on the right.
  assert.equal(at(plot, x + r, y), "Coffee, cups 50");
  assert.equal(at(plot, x - r * 0.7, y + r * 0.7), "Tea, cups 25");
  assert.equal(at(plot, x - r * 0.7, y - r * 0.7), "Other, cups 25");
  assert.equal(at(plot, x, y), null);
  assert.equal(at(plot, 250, y), "Tea, cups 25");
});

test("one part is a whole ring, and nothing is no ring", () => {
  const one = drawn(chartOf(SLICED, slices(7)));
  isWhole(one);
  assert.equal(paths(one)[0]!.split("A").length - 1 >= 4, true);
  assert.equal(typeof plotOf(chartOf(SLICED, slices(0)), 300, 150), "string");
});

test("each box of a treemap is as large as its share", () => {
  const values = [4820, 2410, 1120, 520, 430];
  const tiles = values.map((value, up) => ({ up, value, strength: value / 4820, is_rest: false, said: [said("euros", value)] }));
  const plot = drawn(chartOf({ up: words("Coffee", "Cake", "Tea", "Juice", "Water") }, { is: "tiles", series: 0, tiles }), 304, 146);
  const boxes = plot.hits().map(({ area }) => area!);
  const all = values.reduce((sum, value) => sum + value, 0);
  // With the gap on two sides, they fill everything.
  boxes.forEach(({ wide, high }, i) => assert(Math.abs(((wide + 2) * (high + 2)) / (306 * 148) - values[i]! / all) < 1e-9));
  for (const { x, y, wide, high } of boxes) assert(x >= 0 && y >= 0 && x + wide <= 304.001 && y + high <= 146.001);
  assert(boxes.every(({ wide, high }) => Math.max(wide / high, high / wide) < 3));
  assert.deepEqual(labels(plot).slice(0, 2), ["Coffee", "4,820"]);
});

test("the rest of a treemap is last and grey", () => {
  const tiles = [
    { up: 0, value: 10, strength: 1, is_rest: false, said: [] }, { up: 1, value: 30, strength: 1, is_rest: true, said: [] },
  ];
  const plot = drawn(chartOf({ up: words("Tea", "Other") }, { is: "tiles", series: 0, tiles }));
  const last = plot.shapes.at(-1)!;
  assert(last.is === "bars" && last.colour === cssOf("grey"));
});

const STAGES: Mark = {
  is: "stages", series: 0,
  lengths: [
    { up: 0, value: 200, said: [said("people", 200)] },
    { up: 1, value: 120, said: [said("people", { count: 120, all: 200, of: "Came" })] },
    { up: 2, value: 0, said: [said("people", { count: 0, all: 120, of: "Paid" })] },
  ],
};

test("a funnel has the share of the step before beside each bar", () => {
  const plot = drawn(chartOf({ up: words("Came", "Paid", "Came again") }, STAGES));
  assert.deepEqual(labels(plot), ["Came", "200", "Paid", "120", "60%", "Came again", "0", "0%"]);
  assert.equal(told(plot)[1], "Paid, people 120 of 200, Share of Came 60%");
});

test("a band says which rows it stands for and how many are empty", () => {
  const bands = [{ first: 1, rows: 91, empty: [0, 40] }, { first: 92, rows: 91, empty: [0, 91] }, { first: 183, rows: 1, empty: [0, 0] }];
  const series: Chart["series"] = [{ name: "There", colour: "calm" }, { name: "Empty", colour: "orange" }];
  const plot = drawn(chartOf({ across: words("day", "price"), series }, { is: "bands", bands }));
  assert.deepEqual(labels(plot), ["day", "none", "price", "72%"]);
  assert.equal(told(plot)[3], "price, rows 1 to 91, Empty 40 of 91, Share of these 91 rows 44%");
  assert.equal(told(plot)[5], "price, row 183, Empty 0 of 1, Share of this row 0%");
  const names = Array.from({ length: 15 }, (_, i) => `column ${i}`);
  const many = drawn(chartOf({ across: words(...names), series }, { is: "bands", bands: [{ first: 1, rows: 3, empty: names.map(() => 1) }] }));
  assert(!labels(many).includes("33%"), "no room for it");
  // A band that is partly empty is neither calm nor as strong as one that is empty.
  assert.equal(new Set(plot.shapes.map((shape) => ("colour" in shape ? shape.colour : ""))).size, 3);
});

const SHEET: Sheet = {
  heads: [{ name: "drink", is_number: false }, { name: "", is_number: false }, { name: "cups", is_number: true }, { name: "All", is_number: true, is_all: true }],
  rows: [
    { name: "Tea", kind: "plain", cells: [{ is: "bins", across: NUMBER, bins: [{ from: 0, to: 2, value: 3, said: [said("Rows", 3)] }] }, { is: "amount", value: 4, strength: 0.5, said: [said("cups", 4)] }, { is: "none" }] },
    { name: "Milk", kind: "plain", cells: [{ is: "none" }, { is: "amount", value: 8, strength: 1, said: [said("cups", 8)] }, { is: "none" }] },
    { name: "All", kind: "all", cells: [{ is: "none" }, { is: "value", value: 12, weight: "strong" }, { is: "none" }] },
  ],
};
const figure: Figure = { is: "table", about: "cups", now: [], left_out: [], ...SHEET };
const styledTable = (look: Parameters<typeof styled>[1], isShared = false) => {
  const got = styled(figure, look, isShared);
  assert(got.is === "table");
  return got;
};

test("only what says more can be chosen in a table", () => {
  assert.deepEqual(keysOf(SHEET), ["0-0-0", "0-1", "1-1"]);
  assert.deepEqual(tellOf(SHEET, "0-0-0"), { head: "Tea 0 to 2", rows: [{ name: "Rows", words: "3" }] });
  assert.equal(tellOf(SHEET, "1-1")!.head, "Milk, cups");
  assert.equal(tellOf(SHEET, "9-9"), null);
});

test("a table takes the names, the order and the format of a look", () => {
  const got = styledTable({ names: { Milk: "Cow" }, order: ["Milk", "Tea"], format: "0.0 l" });
  // What is all of it stays at the end.
  assert.deepEqual(got.rows.map(({ name }) => name), ["Cow", "Tea", "All"]);
  assert.deepEqual(got.heads.map(({ name }) => name), ["drink", "", "cups", "All"]);
  assert.equal(tellOf(got, "0-1")!.rows[0]!.words, "8.0 l");
  assert.deepEqual(got.left_out, []);
  const less = styledTable({ order: ["Tea", "Nobody"] });
  assert.deepEqual(less.rows.map(({ name }) => name), ["Tea", "All"]);
  assert.deepEqual(less.left_out, ["only some are shown", "nothing here is called “Nobody”, only “drink”, “cups”, “All”, “Tea” and “Milk”"]);
  assert.deepEqual(styledTable({ order: ["Nobody"] }, true).left_out, []);
});

test("the amounts of a look colour a table", () => {
  const cell = SHEET.rows[0]!.cells[1]!;
  assert(cell.is === "amount");
  assert.notEqual(paintsOf(SHEET)(cell).fill, paintsOf(styledTable({ amounts: { from: 0, to: 4 } }))(cell).fill);
});

test("a look reaches the new marks", () => {
  const order = (chart: Chart, look: Parameters<typeof styled>[1]) => {
    const got = styled({ is: "chart", about: "cups", now: [], left_out: [], ...chart }, look, false);
    assert(got.is === "chart");
    return got;
  };
  const ring = order(chartOf(SLICED, slices(50, 25, 25)), { order: ["Tea", "Coffee"], names: { Tea: "Green tea" }, colours: { Tea: "teal" } });
  assert.deepEqual(told(drawn(ring)), ["Green tea, cups 25", "Coffee, cups 50"]);
  assert.equal(ring.series[0]!.colour, "teal");
  const funnel = order(chartOf({ up: words("Came", "Paid", "Came again") }, STAGES), { names: { Paid: "Bought" } });
  assert.equal(labels(drawn(funnel))[2], "Bought");
  const bands = order(chartOf({ across: words("day", "price"), series: [] }, { is: "bands", bands: [{ first: 1, rows: 4, empty: [0, 1] }] }), { order: ["price"] });
  assert.deepEqual(labels(drawn(bands)), ["price", "25%"]);
});
