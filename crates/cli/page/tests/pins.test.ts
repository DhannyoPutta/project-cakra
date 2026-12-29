// The charts of the canvas: their cards and wires, and which parts fit a result.

import assert from "node:assert/strict";
import { test } from "node:test";
import { sizeOf, type Card } from "../src/canvas/cards.ts";
import { beside, layoutOf, placing } from "../src/canvas/layout.ts";
import { closedTo } from "../src/canvas/pull.ts";
import { tidy } from "../src/canvas/tidy.ts";
import { cardsOf, drawable, fitting, found, heightFor, isReady, stepOfChart, titleOf, wiresOf, type Fit } from "../src/charts/charts.ts";
import { counted, kindOf, stepWords } from "../src/proposals/proposals.ts";
import type { PartKind, Setting } from "../src/views/making.ts";
import { EMPTY, type Column, type Shows, type View } from "../src/views/views.ts";
import { cafe, cafeState } from "./cafe.ts";

const chart = (name: string, shows: Partial<Shows>, mistake: View["mistake"] = null): View => ({
  name, title: null, version: "1", mistake, cards: mistake ? [] : [{ ...EMPTY, ...shows, line: 1, mistake: null }],
});
const show = (part: string, settings: Record<string, string>) => ({ show: { part, settings } });
const setting = (name: string, is: Setting["takes"]["is"], is_needed = true) => ({ name, about: "", takes: { is }, is_needed }) as Setting;
const part = (name: string, settings: Setting[]): PartKind => ({ name, title: name.replaceAll("_", " "), group: "Some", about: "", settings: [setting("from", "table"), ...settings] });
const PARTS = [
  part("box_plot", [setting("of", "numbers"), setting("by", "column", false)]),
  part("line_chart", [setting("across", "column"), setting("of", "numbers")]),
  part("histogram", [setting("of", "numbers")]),
  part("bubble_chart", [setting("across", "column"), setting("of", "numbers"), setting("size", "numbers")]),
  part("progress_bar", [setting("of", "numbers"), setting("goal", "number")]),
  { ...part("table_diff", [setting("by", "column")]), settings: [setting("before", "table"), setting("after", "table"), setting("by", "column")] },
  { ...part("image_grid", []), settings: [setting("images", "images")] },
];
const DAILY: Column[] = [{ name: "day", type: "DATE" }, { name: "cups", type: "INTEGER" }];
const names = (fits: Fit[]) => fits.map(({ part }) => part.name);
const fitOf = (fits: Fit[], name: string) => fits.find(({ part }) => part.name === name)!;

test("a chart has a wire from each result that it draws, and none twice", () => {
  const { steps } = cafeState();
  const line = chart("cups", show("line_chart", { from: "daily", across: "date", of: "cups" }));
  assert.deepEqual(wiresOf([line], steps!), [{ from: "daily", result: "output", to: "chart-cups", input: null, label: null }]);
  const both = chart("both", { ...show("table_diff", { before: "daily", after: "forecast.cups", by: "date" }), table: "daily" });
  assert.deepEqual(wiresOf([both], steps!).map(({ from, result }) => `${from}.${result}`), ["daily.output", "forecast.cups"]);
  assert.equal(stepOfChart(both, steps!), "daily");
  // Neither a mistake nor a step that is gone has one.
  assert.deepEqual(wiresOf([chart("bad", {}, { line: 1, message: "no" }), chart("old", { table: "gone" })], steps!), []);
  assert.equal(stepOfChart(chart("old", { table: "gone" }), steps!), null);
});

test("without a title, a chart is called what it is", () => {
  const parts = [{ name: "roc_curve", title: "ROC curve" }];
  assert.equal(titleOf(chart("one", { title: "Mine", ...show("roc_curve", {}) }), parts), "Mine");
  assert.equal(titleOf(chart("one", show("roc_curve", {})), parts), "ROC curve");
  assert.equal(titleOf(chart("one", show("box_plot", {})), []), "Box plot");
  assert.equal(titleOf(chart("my_file", { value: "total" }), parts), "My file");
});

test("a card is as high as its chart, in whole squares, and stands beside its step", () => {
  assert.deepEqual([heightFor(181), heightFor(200)], [200, 200]);
  const { cards, wires } = cafe();
  const one = chart("cups", show("line_chart", { from: "daily", across: "date", of: "cups" }));
  const all: Card[] = [...cards, ...cardsOf([one], [], new Map([["chart-cups", 260]]))];
  const ways = [...wires, ...wiresOf([one], cafeState().steps!)];
  assert.deepEqual(sizeOf(all.at(-1)!), { width: 300, height: 260 });
  const lay = (saved = new Map()) => layoutOf(all, ways, tidy(all, ways), saved);
  const start = lay();
  const [daily, own] = [start.places.get("daily")!, start.places.get("chart-cups")!];
  assert(own.x > daily.x);
  // Where the wire was let go is its connection point, one square below its top.
  const at = { x: daily.x + 600, y: daily.y + 900 };
  const place = beside(start, "daily", at, true, 20);
  assert.deepEqual(lay(new Map([["chart-cups", place]])).places.get("chart-cups"), { x: Math.round(at.x / 20) * 20, y: at.y - 20 });
  // No wire goes into it by hand, and none comes out.
  assert(closedTo("daily", all, ways).has("chart-cups"));
});

test("a step that feeds only charts keeps no place by them, because they can go", () => {
  const { cards } = cafe();
  const shopping = cards.filter(({ name }) => name === "shopping");
  const one = chart("cups", { table: "shopping" });
  const all = [...shopping, ...cardsOf([one], [], new Map())];
  const ways = wiresOf([one], cafeState().steps!);
  const layout = layoutOf(all, ways, tidy(all, ways), new Map());
  const at = layout.places.get("shopping")!;
  assert.equal(placing(layout, "shopping", { x: at.x - 100, y: at.y }).get("shopping")!.before, null);
  assert.equal(placing(layout, "chart-cups", { x: 900, y: 40 }).get("chart-cups")!.after, "shopping");
});

test("the parts that show at once come first, and over time first of all a line", () => {
  const fits = fitting(PARTS, { name: "daily", is: "table" }, "", DAILY);
  assert.deepEqual(names(fits), ["line_chart", "histogram", "box_plot", "progress_bar", "table_diff", "bubble_chart", "image_grid"]);
  assert.deepEqual(fitOf(fits, "line_chart").show.settings, { from: "daily", across: "day", of: "cups" });
  assert(isReady(fitOf(fits, "histogram")));
  assert.equal(names(fitting(PARTS, { name: "daily", is: "table" }, "", DAILY.slice(1)))[0], "histogram");
});

test("the bars and the facts get the columns that they need besides", () => {
  const either = [part("bar_chart", ["across", "by"].map((name) => setting(name, "column", false))), part("key_facts", ["name", "of"].map((name) => setting(name, "column", false)))];
  const shop: Column = { name: "shop", type: "VARCHAR" };
  const [day, cups] = DAILY as [Column, Column];
  const of = (columns: Column[], rows: number | null, name: string) => fitOf(fitting(either, { name: "daily", is: "table" }, "", columns, rows), name).show.settings;
  assert.deepEqual(of([day, shop, cups], 9, "bar_chart"), { from: "daily", by: "shop", of: "cups" });
  assert.deepEqual(of(DAILY, 9, "bar_chart"), { from: "daily", across: "day", of: "cups" });
  assert.deepEqual(of([shop], 9, "bar_chart"), { from: "daily", by: "shop" });
  assert.deepEqual(of([shop, day], null, "key_facts"), { from: "daily", name: "shop", of: "day" });
  // One row is a fact for each column.
  assert.deepEqual(of([shop, day], 1, "key_facts"), { from: "daily" });
  assert.deepEqual(of([shop], 9, "key_facts"), { from: "daily" });
});

test("a part that does not fit says why, and one that needs more asks for it", () => {
  const fits = fitting(PARTS, { name: "daily", is: "table" }, "", DAILY);
  const said = (name: string) => [fitOf(fits, name).lacks, fitOf(fits, name).asks];
  assert.deepEqual(said("bubble_chart"), ["Needs 2 columns of numbers", null]);
  assert.deepEqual(said("image_grid"), ["Needs images", null]);
  assert.deepEqual(said("progress_bar"), [null, "Goal"]);
  // It could only compare the table with itself.
  assert.deepEqual(said("table_diff"), [null, "After"]);
  assert(!isReady(fitOf(fits, "table_diff")) && !isReady(fitOf(fits, "bubble_chart")));
  const words = fitting(PARTS, { name: "daily", is: "table" }, "", [{ name: "place", type: "VARCHAR" }]);
  assert.equal(fitOf(words, "histogram").lacks, "Needs a column of numbers");
  const images = fitting(PARTS, { name: "photos", is: "images" }, "photos", []);
  assert.equal(names(images)[0], "image_grid");
  assert.equal(fitOf(images, "histogram").lacks, "Needs a table");
});

test("the search finds the name first", () => {
  const fits = fitting(PARTS, { name: "daily", is: "table" }, "", DAILY);
  assert.deepEqual(names(found(fits, "plot box")), ["box_plot"]);
  assert.equal(found(fits, "  ").length, fits.length);
  assert.deepEqual(found(fits, "nothing"), []);
});

test("a step inside others can be drawn too, because a chart lets it keep its result", () => {
  const steps = cafeState().steps!.map((step) => (step.name === "daily" ? { ...step, standing: { ...step.standing, is: "inside" as const } } : step));
  assert(drawable(steps).some(({ name }) => name === "daily"));
});

test("a proposal can bring a chart", () => {
  assert.deepEqual(kindOf("charts/cups.toml"), { kind: "chart", title: "cups" });
  assert.equal(counted(["daily", "views/week.toml", "charts/a.toml", "charts/b.toml"]), "1 step, 1 view and 2 charts");
  const of = (is: string) => stepWords({ name: "charts/cups.toml", is, files: [], used_by: [], view: null } as never);
  assert.deepEqual([of("new"), of("changed"), of("gone")], ["a new chart on the canvas", "chart changed", "goes away"]);
});
