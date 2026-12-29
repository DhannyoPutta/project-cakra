import assert from "node:assert/strict";
import { test } from "node:test";
import { begin, fillSettings, isWholeShow, search, withSetting, wordsFor, type PartKind, type Setting } from "../src/views/making.ts";
import { EMPTY, finished } from "../src/views/views.ts";

const setting = (name: string, takes: Setting["takes"], is_needed = true): Setting => ({ name, about: `the ${name}`, takes, is_needed });
const part = (name: string, group: string, ...settings: Setting[]): PartKind =>
  ({ name, title: name.replace("_", " "), group, about: `What ${name} is for.`, settings: [setting("from", { is: "table" }), ...settings] });

const histogram = part("histogram", "Spread", setting("of", { is: "numbers" }), setting("bins", { is: "whole", from: 1, to: 200 }, false));
const box = part("box_plot", "Spread", setting("of", { is: "numbers" }), setting("by", { is: "column" }, false));
const points = part("points", "Relation", setting("across", { is: "column" }), setting("of", { is: "numbers" }), setting("by", { is: "column" }, false));
const FIRSTS = { table: "daily", images: "photos" };
const parts = [histogram, points, box];
const columns = [{ name: "id", type: "BIGINT" }, { name: "day", type: "DATE" }, { name: "Cups", type: "DOUBLE" }, { name: "shop", type: "VARCHAR" }];

test("parts are found by all words of their name, group and text", () => {
  const found = (words: string) => search(parts, words).map(([group, parts]) => [group, ...parts.map(({ name }) => name)]);
  assert.deepEqual(found(""), [["Spread", "histogram", "box_plot"], ["Relation", "points"]]);
  assert.deepEqual(found("BOX spread"), [["Spread", "box_plot"]]);
  assert.deepEqual(found("points spread"), []);
  // Others only speak about it. Enter takes the first.
  const dots = { ...part("dots", "Relation"), about: "Unlike a histogram, shows each row." };
  const density = { ...part("density", "Spread"), about: "Unlike a histogram, compares groups." };
  const first = search([dots, density, ...parts], "histogram").map(([group, parts]) => [group, ...parts.map(({ name }) => name)]);
  assert.deepEqual(first, [["Spread", "histogram", "density"], ["Relation", "dots"]]);
});

test("a part begins with a table and with columns that fit", () => {
  const empty = begin(points, FIRSTS, null, undefined);
  assert.deepEqual(empty.settings, { from: "daily", across: "", of: "" });
  assert.equal(isWholeShow(empty), false);
  const filled = fillSettings(empty, points, columns, false);
  assert.deepEqual(filled.settings, { from: "daily", across: "day", of: "id" });
  assert.equal(isWholeShow(filled), true);
  // Both need a number, and never get the same one.
  const two = fillSettings(empty, points, [columns[0]!, columns[2]!], false);
  assert.deepEqual(two.settings, { from: "daily", across: "Cups", of: "id" });
  // Nothing fits, so somebody has to choose.
  assert.equal(isWholeShow(fillSettings(empty, points, [columns[3]!], false)), false);
});

test("what somebody said stays, unless they chose another table", () => {
  const show = { part: "scatter_plot", settings: { from: "daily", across: "day", of: "cups", by: "gone" } };
  assert.deepEqual(fillSettings(show, points, columns, false), show);
  assert.deepEqual(fillSettings(show, points, columns, true).settings, { from: "daily", across: "day", of: "cups" });
  const other = begin(box, { ...FIRSTS, table: "sales" }, show, points);
  assert.deepEqual(other.settings, { from: "daily", of: "cups", by: "gone" });
  assert.deepEqual(begin(histogram, { ...FIRSTS, table: "sales" }, { ...show, settings: { of: 5 } }, undefined).settings, { from: "sales", of: "" });
});

test("a setting that is not needed goes out of the file when it is empty", () => {
  const [, of, bins] = histogram.settings;
  const show = withSetting({ part: "histogram", settings: { from: "daily", of: "cups" } }, bins!, 12);
  assert.deepEqual(show.settings, { from: "daily", of: "cups", bins: 12 });
  assert.deepEqual(withSetting(show, bins!, null).settings, { from: "daily", of: "cups" });
  assert.equal(isWholeShow(withSetting(show, of!, null)), false);
  // The file never loses it because of that.
  const half = withSetting(show, of!, null);
  assert.deepEqual(finished({ ...EMPTY, show: half }).show, half);
});

test("settings have words that somebody understands", () => {
  assert.deepEqual(["from", "of", "bins", "false_alarms"].map((name) => wordsFor(setting(name, { is: "text" }))), ["Result", "Numbers", "Bars", "False alarms"]);
});
