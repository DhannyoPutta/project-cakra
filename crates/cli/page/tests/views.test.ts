import assert from "node:assert/strict";
import { test } from "node:test";
import {
  EMPTY, finished, fillColumns, firstColumns, isThere, placeOf, saysNothing, sourceOf, sourcesFor, resultsOf, usedBy, valueOf, versionOf, type Shows,
} from "../src/views/views.ts";
import { cafeState } from "./cafe.ts";

const steps = cafeState().steps!;
const card = (some: Partial<Shows>): Shows => ({ ...EMPTY, ...some });

test("each place on a card offers what fits", () => {
  assert.deepEqual(sourcesFor("table", steps), ["sales", "daily", "forecast.cups", "shopping"]);
  assert.deepEqual(sourcesFor("value", steps), ["sales", "daily", "forecast.busiest", "forecast.cups", "shopping"]);
  assert.deepEqual(sourcesFor("picture", steps), ["chart"]);
  // A drawing in SVG can hold a program, so it is no image for a part.
  const typed = (type: string) => steps.map((step) => (step.name === "chart" ? { ...step, results: step.results.map((one) => ({ ...one, type })) } : step));
  assert.deepEqual([steps, typed("folder"), typed("svg")].map((all) => sourcesFor("images", all)), [["chart"], ["chart"], []]);
});

test("a large value is a value or a table with only one", () => {
  const value = (from: string) => valueOf(sourceOf(from, steps)!);
  const busiest = steps.find(({ name }) => name === "forecast")!.looks[0]!;
  assert.deepEqual(value("forecast.busiest"), { value: busiest.value });
  assert("why" in (value("daily") as object));
  const unseen = steps.map((step) => ({ ...step, looks: [], rows: null }));
  assert.equal(valueOf(sourceOf("daily", unseen)!), "soon");
  assert.equal(sourceOf("nobody", steps), null);
});

test("a result from an earlier run is there, and one that never ran is not", () => {
  const daily = sourceOf("daily", steps)!;
  const own = daily.step.results[0]!;
  const as = (is_there: boolean, is_old: boolean) =>
    isThere({ ...daily, step: { ...daily.step, results: [{ ...own, is_there, is_old }] } });
  assert.deepEqual([as(true, false), as(false, true), as(false, false)], [true, true, false]);
});

test("charts are read again when a result can be another one", () => {
  const daily = steps.find(({ name }) => name === "daily")!;
  const sales = steps.find(({ name }) => name === "sales")!;
  assert.equal(versionOf(daily, { looks: 1 }), versionOf(daily, { looks: 2 }));
  assert.notEqual(versionOf(sales, { looks: 1 }), versionOf(sales, { looks: 2 }));
  assert.notEqual(versionOf(daily, { looks: 1 }), versionOf({ ...daily, standing: { ...daily.standing, ran_at: 1 } }, { looks: 1 }));
});

test("a new chart begins with time and the first number", () => {
  const columns = [{ name: "id", type: "BIGINT" }, { name: "day", type: "DATE" }, { name: "cups", type: "HUGEINT" }];
  assert.deepEqual(firstColumns(columns), { across: "day", number: "id" });
  assert.deepEqual(firstColumns(columns.slice(2)), { across: "cups", number: "cups" });
  assert.deepEqual(firstColumns([{ name: "who", type: "VARCHAR" }]), { across: "who", number: null });
});

test("what nobody finished does not go into the file", () => {
  const line = { way: "line" as const, columns: ["cups"], from: "daily", name: " ", colour: null };
  const half = card({ title: " ", across: "day", rows: 5, draw: [line, { ...line, way: "band" }, { ...line, columns: [""] }] });
  assert.deepEqual(finished(half), card({ across: "day", draw: [{ ...line, name: null }] }));
  assert.equal(saysNothing(finished(card({ title: "a", note: "b", across: "day" }))), true);
  assert.equal(saysNothing(finished(card({ text: "a" }))), false);
});

test("a card is found again after somebody changed the file", () => {
  const inFile = (text: string) => ({ ...card({ text }), line: 1 });
  const [a, b, c] = [inFile("a"), inFile("b"), inFile("c")];
  assert.equal(placeOf([a, b], 1, b), 1);
  assert.equal(placeOf([c, a, b], 1, b), 2);
  assert.equal(placeOf([a, c], 1, b), null);
  assert.equal(placeOf([c, b, b], 0, b), null, "nobody knows which one");
});

test("all that a card shows is known by name", () => {
  const line = { way: "line" as const, columns: ["cups"], from: "daily", name: null, colour: null };
  assert.deepEqual(usedBy(card({ value: "forecast.busiest", table: "daily", draw: [line, line] })), ["forecast.busiest", "daily"]);
});

test("a column that somebody wrote is never replaced on its own", () => {
  const known = [{ name: "day", type: "DATE" }, { name: "cups", type: "BIGINT" }, { name: "high", type: "BIGINT" }];
  const line = { way: "line" as const, columns: ["High"], from: "daily", name: null, colour: null };
  assert.deepEqual(fillColumns(line, known, false).columns, ["High"]);
  assert.deepEqual(fillColumns({ ...line, columns: ["gone"] }, known, false).columns, ["gone"]);
  assert.deepEqual(fillColumns({ ...line, columns: [] }, known, false).columns, ["cups"]);
  assert.deepEqual(fillColumns({ ...line, way: "band" }, known, false).columns, ["High", "cups"]);
  assert.deepEqual(fillColumns({ ...line, columns: ["low", "high"] }, known, false).columns, ["low"]);
  // Somebody chose another table: what is not in it goes.
  assert.deepEqual(fillColumns(line, known, true).columns, ["High"]);
  assert.deepEqual(fillColumns({ ...line, columns: ["gone"] }, known, true).columns, ["cups"]);
});

test("a part reads what its settings name, and one that compares reads two", () => {
  const settings = (settings: Record<string, string>) => resultsOf({ part: "any", settings } as Parameters<typeof resultsOf>[0]);
  assert.deepEqual(settings({ from: "sales", with: "events" }), ["sales", "events"]);
  assert.deepEqual(settings({ from: "shops", before: "old_menu", after: "new_menu" }), ["shops"]);
  assert.deepEqual(settings({ before: "yesterday", after: "today", by: "id" }), ["yesterday", "today"]);
});
