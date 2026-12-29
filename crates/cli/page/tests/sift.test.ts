// What somebody wants to see of a table: how it is asked for, and how it is said.

import assert from "node:assert/strict";
import { test } from "node:test";
import {
  deedOf, endOf, filterWords, isNothing, nextSort, NOTHING, questionOf, sizeWords, titleOf, toggled, wayOf, withDays, withFilter, type Filter,
} from "../src/panel/sift.ts";

test("a column sorts up, then down, and then not at all", () => {
  const up = nextSort(null, "a");
  const down = nextSort(up, "a");
  assert.deepEqual([up, down, nextSort(down, "a")], [{ column: "a", down: false }, { column: "a", down: true }, null]);
  assert.deepEqual(nextSort(down, "b"), { column: "b", down: false });
});

test("a table is called like its file or its step", () => {
  const of = (kind: string, file: string | null, many = 1) =>
    titleOf({ kind, name: "step", file, results: Array.from({ length: many }) as never }, "first");
  assert.deepEqual(of("data", "data/2026/visits.csv"), { name: "visits.csv", from: "in data/2026" });
  assert.deepEqual(of("data", "visits.csv"), { name: "visits.csv", from: "" });
  assert.deepEqual(of("data", null), { name: "step", from: "" });
  assert.deepEqual(of("sql", "nodes/step.sql"), { name: "step", from: "from nodes/step.sql" });
  assert.deepEqual(of("python", "step.py", 2), { name: "first", from: "from step.py" });
  assert.deepEqual(of("command", null), { name: "step", from: "" });
});

test("the size of a table is said, and with a filter how much of it fits", () => {
  const table = { columns: [{ name: "a", type: "DATE" }], more_columns: 0, all_rows: 24000, fits: 24000 };
  const part = { ...NOTHING, search: "a" };
  assert.equal(sizeWords(NOTHING, table), "24,000 rows, 1 column");
  assert.equal(sizeWords(NOTHING, { ...table, more_columns: 20 }), "24,000 rows, 21 columns");
  assert.equal(sizeWords(part, { ...table, fits: 7 }), "7 of 24,000 rows");
  // Nobody counts a large file only to say it.
  assert.equal(sizeWords(NOTHING, { ...table, all_rows: null }), "1 column");
});

test("what somebody can say about a column depends on what is in it", () => {
  const all = { BIGINT: "number", "DECIMAL(9,2)": "number", DATE: "day", TIMESTAMP_NS: "day", "TIMESTAMP WITH TIME ZONE": "day", VARCHAR: "values", BOOLEAN: "values", TIME: "values", "DATE[]": "values" };
  for (const [type, way] of Object.entries(all)) assert.equal(wayOf({ type }), way, type);
});

test("an end counts once it is a whole number or day", () => {
  for (const [text, end] of [["4,000,000", "4000000"], [" -1.5 ", "-1.5"], ["1e6", "1e6"], ["", null], ["-", null], ["4o", null]] as const) {
    assert.equal(endOf(text, "number"), end, text);
  }
  for (const [text, end] of [["2026", "2026"], ["2026-03", "2026-03"], ["2026-03-01T18:30", "2026-03-01 18:30"], ["2026-0", null], ["1 March", null]] as const) {
    assert.equal(endOf(text, "day"), end, text);
  }
});

test("only what says something is asked", () => {
  const filters: Filter[] = [
    { column: "n", type: "BIGINT", from: "1,000", to: "x" },
    { column: "day", type: "DATE", to: "2026-0" },
    { column: "shop", type: "VARCHAR", among: ["Harbour", null] },
    { column: "note", type: "VARCHAR", has: " rain " },
  ];
  assert.deepEqual(questionOf({ sort: null, search: "  ", filters }), {
    sort: null,
    search: "",
    filters: [{ column: "n", from: "1000" }, { column: "shop", among: ["Harbour", null] }, { column: "note", has: "rain" }],
  });
  assert(isNothing(NOTHING) && !isNothing({ ...NOTHING, filters }));
});

test("a filter that says nothing any more goes away, and the others keep their place", () => {
  const [a, b]: Filter[] = [{ column: "a", type: "BIGINT", from: "1" }, { column: "b", type: "BIGINT", to: "2" }];
  assert.deepEqual(withFilter([], a!), [a]);
  const changed = { ...a!, from: "3" };
  assert.deepEqual(withFilter([a!, b!], changed), [changed, b]);
  assert.deepEqual(withFilter([a!, b!], { ...a!, from: " " }), [b]);
  // Nobody wants to see no row at all, but it is what somebody said.
  assert.deepEqual(withFilter([], { column: "c", type: "VARCHAR", among: [] }).length, 1);
});

test("values are taken away and put back one by one", () => {
  const all = ["a", "b", null];
  assert.deepEqual(toggled(all, undefined, "a"), ["b", null]);
  assert.deepEqual(toggled(all, ["b", null], null), ["b"]);
  assert.deepEqual(toggled(all, ["b"], "a"), ["a", "b"]);
  assert.equal(toggled(all, ["b", null], "a"), undefined);
});

test("a filter is said in a few words", () => {
  const all: [Filter, string][] = [
    [{ column: "n", type: "BIGINT", from: "4000000" }, "n: from 4,000,000"],
    [{ column: "n", type: "BIGINT", from: "1", to: "2" }, "n: 1 to 2"],
    [{ column: "day", type: "DATE", to: "2026-03" }, "day: up to 2026-03"],
    [{ column: "n", type: "BIGINT", from: "x" }, "n: …"],
    [{ column: "s", type: "VARCHAR", among: ["a", null] }, "s: a, empty"],
    [{ column: "s", type: "VARCHAR", among: ["a", " ", "c", "d"] }, "s: a, blank text and 2 more"],
    [{ column: "s", type: "VARCHAR", among: [] }, "s: none"],
    [{ column: "s", type: "VARCHAR", has: "rain" }, "s: with “rain”"],
  ];
  for (const [filter, words] of all) assert.equal(filterWords(filter), words);
});

test("the question before a large table names what somebody did", () => {
  const sort = { column: "visitors", down: false };
  const filter: Filter = { column: "shop", type: "VARCHAR", among: ["a"] };
  const said = (...both: Parameters<typeof deedOf>) => {
    const { words, column, button } = deedOf(...both);
    return [words, column, button];
  };
  assert.deepEqual(said(NOTHING, { ...NOTHING, sort }), ["Sorting by", "visitors", "Sort"]);
  assert.deepEqual(said({ ...NOTHING, sort }, { ...NOTHING, sort, filters: [filter] }), ["Filtering by", "shop", "Filter"]);
  assert.deepEqual(said(NOTHING, { ...NOTHING, search: "rain" }), ["Searching", undefined, "Search"]);
});

test("a day of the calendar changes only the end that it is for", () => {
  const typed: Filter = { column: "day", type: "TIMESTAMP", from: "2026-01-12 08:15", to: "2026-0" };
  assert.deepEqual(withDays(typed, { from: "2026-01-12", to: "2026-01-14" }), { ...typed, to: "2026-01-14" });
  assert.deepEqual(withDays(typed, { from: "2026-01-10", to: null }), { ...typed, from: "2026-01-10" });
  const both = { ...typed, to: "2026-01-14 09:00" };
  assert.deepEqual(withDays(both, { from: "2026-01-13", to: "2026-01-14" }), { ...both, from: "2026-01-13" });
  assert.deepEqual(withDays(both, { from: "2026-01-20", to: null }), { ...both, from: "2026-01-20", to: "" });
});
