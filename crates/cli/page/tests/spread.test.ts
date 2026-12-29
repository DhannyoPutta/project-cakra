// The marks over time and those that show how numbers spread: areas, small charts, days, plans,
// candles, violins, curves below each other, and the line of shares.

import assert from "node:assert/strict";
import { test } from "node:test";
import type { Axis, Chart, Figure, Mark, Said, Spread } from "../src/parts/chart/figure.ts";
import { styled } from "../src/parts/chart/look.ts";
import { plotOf, type Plot } from "../src/parts/chart/plot.ts";
import { timelineOf } from "../src/parts/chart/timeline.ts";

const DAY = 86_400_000;
const TIME: Axis = { is: "time", name: null, is_day: true };
const NUMBER: Axis = { is: "number", name: null, from: null, to: null, is_whole: false };
const words = (...words: string[]): Axis => ({ is: "words", name: null, words });
const LONG = "Station Square and everything that is around it, also on Sundays";
const TWO = [{ name: "Coffee", colour: "blue" }, { name: "Tea", colour: "orange" }];

const made = (marks: Mark[], more: Partial<Chart> = {}): Chart => ({ across: TIME, up: { ...NUMBER, name: "cups" }, series: [TWO[0]!], marks, ...more });
const checked = (plot: Plot | string): Plot => {
  assert(typeof plot !== "string", String(plot));
  for (const shape of plot.shapes) if ("path" in shape) assert(!/NaN|Infinity|undefined/.test(shape.path), shape.path);
  return plot;
};
const drawn = (chart: Chart, hidden?: Set<number>) => checked(plotOf(chart, 300, 150, hidden));
const told = (plot: Plot) => plot.hits().map(({ tell }) => {
  const { head, rows } = tell();
  return [head, ...rows.map(({ name, words }) => `${name} ${words}`.trim())].join(", ");
});
const pathOf = ({ shapes }: Plot, at = 0) => {
  const shape = shapes[at]!;
  assert("path" in shape);
  return shape.path;
};
const wordsOf = ({ labels }: Plot) => labels.map(({ words }) => words);
const said = (name: string, value: Said["value"]): Said[] => [{ name, value }];
/** All numbers of a path that are a height. */
const heights = (path: string) => [...path.matchAll(/,(-?[\d.]+)/g)].map(([, y]) => Number(y));

const areas = [
  { is: "line", series: 0, is_filled: true, points: [[0, 10], [DAY, 20], [2 * DAY, null], [3 * DAY, 30]] },
  { is: "line", series: 1, is_filled: true, points: [[0, 30], [DAY, 0], [2 * DAY, null], [3 * DAY, 10]] },
] satisfies Mark[];

test("one area begins at 0 and has its line on top", () => {
  const one = drawn(made([{ is: "line", series: 0, is_filled: true, points: [[0, 100], [DAY, 120]] }]));
  assert.deepEqual(one.shapes.map(({ is }) => is), ["area", "line"]);
  assert.equal(Math.max(...heights(pathOf(one))), one.bottom);
  assert(wordsOf(one).includes("0"));
});

test("areas stand on each other, and one that is hidden leaves no hole", () => {
  const both = drawn(made(areas, { series: TWO, bars: "stacked" }));
  assert.deepEqual(told(both), [
    "1 January 1970, Coffee 10, Tea 30, All 40", "2 January 1970, Coffee 20, Tea 0, All 20",
    "3 January 1970, Coffee empty, Tea empty", "4 January 1970, Coffee 30, Tea 10, All 40",
  ]);
  // The second begins where the first ends, and the dots are on the edges.
  const [first, second] = both.hits()[0]!.chosen.is === "place" ? (both.hits()[0]!.chosen as { spots: { y: number }[] }).spots : [];
  assert(second!.y < first!.y);
  assert(heights(pathOf(both, 2)).some((y) => Math.abs(y - first!.y) < 0.1));
  const one = drawn(made(areas, { series: TWO, bars: "stacked" }), new Set([0]));
  assert.equal(told(one)[0], "1 January 1970, Tea 30");
  assert.equal(Math.max(...heights(pathOf(one))), one.bottom);
});

test("areas as shares reach from 0 to 100% and say the amounts", () => {
  const shares = drawn(made(areas, { series: TWO, bars: "shares" }));
  assert.equal(told(shares)[0], "1 January 1970, Coffee 10 of 40 (25%), Tea 30 of 40 (75%)");
  assert(wordsOf(shares).includes("100%"));
});

test("small charts have the same axes, and each says its newest value", () => {
  const names = ["Harbour", LONG, "Kiosk"];
  const chart = made(names.map((_, series): Mark => ({ is: "line", series, points: [[0, 10 * (series + 1)], [DAY, series === 2 ? null : 20]] })), {
    is_split: true, series: names.map((name) => ({ name, colour: "blue" })), up: { ...NUMBER, name: "cups", from: 0 },
  });
  const plot = drawn(chart);
  assert.equal(plot.says, "each from 0 to 30, 1 January to 2 January");
  assert.deepEqual(told(plot), [
    "Harbour, 1 January 1970, cups 10", "Harbour, 2 January 1970, cups 20", `${LONG}, 1 January 1970, cups 20`, `${LONG}, 2 January 1970, cups 20`, "Kiosk, 1 January 1970, cups 30",
  ]);
  // The same value is as high in each of them.
  const wide = checked(plotOf(chart, 600, 150));
  const hits = wide.hits();
  assert.equal(hits[1]!.at.y, hits[3]!.at.y);
  const [name, value] = wide.labels.slice(2, 4);
  assert(name!.words.endsWith("…") && name!.x + name!.words.length * 7 < value!.x);
  assert.deepEqual(plot.newest().map(({ value }) => value), ["2 January", 20, 20]);
  // Names that need the room get wider charts, and so fewer beside each other.
  const short = made(chart.marks, { ...chart, series: ["A", "B", "C"].map((name) => ({ name, colour: "blue" })) });
  assert(checked(plotOf(short, 330, 150)).height < checked(plotOf(chart, 330, 150)).height);
  // Many of them go on below, and a narrow card has fewer beside each other.
  const many = made(Array.from({ length: 12 }, (_, series): Mark => ({ is: "line", series, points: [[0, 1], [DAY, 2]] })), {
    is_split: true, series: Array.from({ length: 12 }, (_, i) => ({ name: `Shop ${i}`, colour: "blue" })),
  });
  assert(checked(plotOf(many, 180, 150)).height > checked(plotOf(many, 400, 150)).height);
  assert.deepEqual(drawn(many).newest().at(-1), { name: "", value: "and 9 more" });
});

test("small charts keep to their own room if somebody chose the ends", () => {
  const cut = drawn(made([0, 1].map((series): Mark => ({ is: "line", series, points: [[0, 5], [DAY, 100]] })), { is_split: true, series: TWO, up: { ...NUMBER, from: 0, to: 20 } }));
  assert.deepEqual(told(cut), ["Coffee, 1 January 1970, 5", "Tea, 1 January 1970, 5"]);
  assert(cut.shapes.filter(({ is, ...shape }) => is === "line" && "window" in shape).length === 2);
});

test("a calendar has Monday on top, and a day without rows is not a day with 0", () => {
  // The first day of 1970 was a Thursday, so the fifth day begins a week.
  const days = [0, 1, 2, 3, 4, 5].map((day) => ({ at: day * DAY, value: day === 1 ? null : day === 2 ? 0 : day, said: said("cups", day === 1 ? "no rows" : day) }));
  const plot = drawn(made([{ is: "days", days, ramp: { from: 0, to: 5, name: "cups" } }]));
  const hits = plot.hits();
  assert.equal(told(plot)[1], "Fri, 2 January 1970, cups no rows");
  assert.equal(told(plot)[4], "Mon, 5 January 1970, cups 4");
  assert(hits[4]!.at.x > hits[3]!.at.x && hits[4]!.at.y < hits[3]!.at.y);
  assert.equal(hits[0]!.at.x, hits[3]!.at.x);
  const empty = plot.shapes.filter(({ is }) => is === "hollow");
  assert.equal(empty.length, 1);
  assert.equal([...pathOf({ ...plot, shapes: empty }).matchAll(/M/g)].length, 1);
  assert.deepEqual(wordsOf(plot), ["Mon", "Wed", "Fri", "Sun", "Jan"]);
});

test("a calendar of a year names its months without covering any", () => {
  const days = Array.from({ length: 365 }, (_, day) => ({ at: (day + 340) * DAY, value: day % 9, said: [] }));
  for (const width of [220, 300, 600]) {
    const plot = checked(plotOf(made([{ is: "days", days, ramp: { from: 0, to: 8, name: "cups" } }]), width, 150));
    const months = plot.labels.filter(({ y }) => y === 11);
    assert(months.length >= 5 && months.some(({ words }) => words === "Jan 1971"), months.map(({ words }) => words).join());
    months.forEach(({ x, words }, i) => assert(x + words.length * 6 < (months[i + 1]?.x ?? width + 1)));
    assert(plot.hits().every(({ area }) => area!.x + area!.wide <= width));
    // As many shapes as colours, and not as many as days.
    assert(plot.shapes.length <= 10);
  }
});

test("a plan has a line for today only if today is in it", () => {
  const chart = made([
    { is: "spans", series: 0, spans: [{ up: 0, from: 0, to: 7 * DAY, said: said("Days", 7) }] },
    { is: "spans", series: 1, spans: [{ up: 1, from: 7 * DAY, to: 7 * DAY + 1000, said: said("Days", 0) }] },
    { is: "today" },
  ], { series: TWO, up: words("Design", LONG) });
  const noon = new Date(1970, 0, 3, 12).getTime();
  const plot = checked(timelineOf(chart, 300, noon));
  assert.equal(plot.says, undefined);
  assert(wordsOf(plot).includes("today"));
  assert.equal(checked(timelineOf(chart, 300, noon + 60 * DAY)).says, "today is after all of them");
  assert.equal(checked(timelineOf(chart, 300, noon - 60 * DAY)).says, "today is before all of them");
  assert(!wordsOf(checked(timelineOf(chart, 300, noon + 60 * DAY))).includes("today"));
  assert.deepEqual(told(plot), ["Design, Coffee, Days 7", `${LONG}, Tea, Days 0`]);
  // A very short one can be seen, and a long name leaves room for the bars.
  const [long, tiny] = plot.hits().map(({ chosen }) => (chosen.is === "box" ? chosen.box : null));
  assert(tiny!.wide >= 2 && long!.wide > 150);
  // One that is hidden is not drawn, and the others stay in their rows.
  assert.deepEqual(told(drawn(chart, new Set([0]))), [`${LONG}, Tea, Days 0`]);
});

test("the days below a plan are round and never cover each other", () => {
  for (const length of [0, 1 / 86_400, 1 / 1440, 1 / 32, 1 / 24, 0.4, 1, 5, 30, 100, 400, 3000, 200_000]) {
    const to = 0.3 * DAY + length * DAY;
    const plot = checked(timelineOf(made([{ is: "spans", series: 0, spans: [{ up: 0, from: 0.3 * DAY, to, said: [] }] }], { up: words("All") }), 300, 0));
    const ticks = plot.labels.filter(({ anchor }) => anchor === "middle");
    assert(ticks.length >= 1 && ticks.length <= 7, `${length} days: ${ticks.length}`);
    ticks.forEach(({ x, words }, i) => {
      const next = ticks[i + 1];
      if (next) assert(x + (words.length + next.words.length) * 3 <= next.x, `${length} days: ${ticks.map(({ words }) => words)}`);
    });
  }
});

const spread = (at: number, more: Partial<Spread> = {}): Spread => ({ at, low: 1, from: 2, middle: 3, to: 4, high: 5, far: [], said: said("Median", 3), ...more });

test("a candle can be seen if its price stayed, and stands inside of the chart", () => {
  const plot = drawn(made([{ is: "boxes", series: 0, style: "candle", boxes: [spread(0), spread(DAY, { from: 3, to: 3 })] }]));
  assert.deepEqual(plot.shapes.map(({ is }) => is), ["whiskers", "bars"]);
  const boxes = plot.hits().map(({ chosen }) => (chosen.is === "box" ? chosen.box : null)!);
  assert(boxes.every(({ x, wide }) => x >= 0 && x + wide <= plot.right));
  const flat = heights(pathOf(plot, 1).split("Z")[1]!);
  assert(flat.length > 0 && /v0a0\.8,0\.8/.test(pathOf(plot, 1)), pathOf(plot, 1));
});

test("a violin is as wide as its curve on both sides, and says its median", () => {
  const curve: [number, number][] = [[1, 0], [3, 1], [5, 0]];
  const plot = drawn(made([{ is: "boxes", series: 0, style: "violin", boxes: [spread(0, { curve }), spread(1)] }], { across: words("Mon", LONG) }));
  assert.deepEqual(told(plot), ["Mon, Median 3", `${LONG}, Median 3`]);
  const xs = [...pathOf(plot).matchAll(/([\d.]+),/g)].map(([, x]) => Number(x));
  const middle = xs[0]!;
  assert.equal(Math.round(Math.max(...xs) - middle), Math.round(middle - Math.min(...xs)));
});

test("points beside their word keep it, also in another order", () => {
  const points: [number, number][] = [[-0.2, 5], [0.1, 6], [0.8, 7], [1.2, 8]];
  const chart = made([
    { is: "dots", series: 0, points }, { is: "boxes", series: 0, style: "middle", boxes: [spread(0), spread(1)] },
  ], { across: words("Mon", "Sun"), answers: "nearest" });
  assert.deepEqual(told(drawn(chart)), ["Mon, Coffee 5", "Mon, Coffee 6", "Sun, Coffee 7", "Sun, Coffee 8"]);
  // The engine is asked for the row where it has it.
  const asked = styled({ is: "chart", about: "", left_out: [], now: [], ...chart }, { order: ["Sun", "Mon"], colours: { Mon: "teal" } }, false);
  assert(asked.is === "chart");
  assert.deepEqual(drawn(asked).hits().map(({ row }) => row), [[0.8, 7], [1.2, 8], [-0.2, 5], [0.1, 6]]);
  assert.equal(new Set(drawn(asked).shapes.filter(({ is }) => is === "far").map((shape) => "colour" in shape && shape.colour)).size, 2);
  // The line of the median lies on the points.
  assert.equal(drawn(chart).shapes.at(-1)!.is, "middles");
  const figure: Figure = { is: "chart", about: "", left_out: [], now: [], ...chart };
  const other = styled(figure, { order: ["Sun", "Mon"] }, false);
  assert(other.is === "chart");
  assert.deepEqual(told(drawn(other)), ["Sun, Coffee 7", "Sun, Coffee 8", "Mon, Coffee 5", "Mon, Coffee 6"]);
});

test("curves below each other share their height, and each row answers", () => {
  const chart = made([{ is: "ridges", series: 0, ridges: [
    { up: 0, points: [[0, 0], [5, 2], [10, 0]], said: said("Median", 5) },
    { up: 1, points: [[0, 0], [5, 1], [10, 0]], said: said("Median", 6) },
  ] }], { across: NUMBER, up: words("Mon", LONG) });
  const plot = drawn(chart);
  assert.deepEqual(told(plot), ["Mon, Median 5", `${LONG}, Median 6`]);
  const high = (at: number) => { const all = heights(pathOf(plot, at)); return Math.max(...all) - Math.min(...all); };
  assert.equal(Math.round(high(0)), Math.round(2 * high(2)));
  assert(Math.min(...heights(pathOf(plot))) >= 0);
  assert(wordsOf(plot).some((word) => word.endsWith("…")));
});

test("a share is steps, and its mark says where", () => {
  const line: Mark = { is: "line", series: 0, is_steps: true, points: [[1, 0], [2, 50], [4, 100]], said: [0, 1, 2].map((count) => said("Rows up to here", { count, all: 2, of: "all" })) };
  const plot = drawn(made([line, { is: "corner", series: 0, at: 4, up: 90, name: "9 of 10 within" }], { across: { ...NUMBER, name: "minutes" }, percent: "up", up: { ...NUMBER, from: 0, to: 100 } }));
  assert.match(pathOf(plot), /^M[\d.]+,[\d.]+V[\d.]+(H[\d.]+V[\d.]+){2}$/);
  assert(wordsOf(plot).includes("9 of 10 within 4") && wordsOf(plot).includes("100%"));
  assert.deepEqual(told(plot).at(-1), "minutes 4, Rows up to here 2 of 2, Share of all 100%");
  // Hidden with its line, and not named where somebody looks only at a part.
  const two = made([line, { ...line, series: 1 }, { is: "corner", series: 0, at: 4, up: 90, name: "" }], { across: NUMBER, series: TWO });
  assert.equal(drawn(two).shapes.filter(({ is }) => is === "rule").length, 1);
  assert.equal(drawn(two, new Set([0])).shapes.filter(({ is }) => is === "rule").length, 0);
  const part = drawn(made([line, { is: "corner", series: 0, at: 4, up: 90, name: "9 of 10 within" }], { across: { ...NUMBER, to: 3 } }));
  assert(!wordsOf(part).some((word) => word.startsWith("9 of 10")));
});
