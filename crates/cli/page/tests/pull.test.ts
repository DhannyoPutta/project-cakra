// Pulling wires, and what the Setup tab offers.

import assert from "node:assert/strict";
import { test } from "node:test";
import { inputPoint, resultPoint, type Card, type Wire } from "../src/canvas/cards.ts";
import { closedTo, needsOf, startAt, wireAt } from "../src/canvas/pull.ts";
import { codeFor, nameFor, sourcesOf, typesFor } from "../src/panel/setup.ts";
import type { State, Step } from "../src/state.ts";

const port = (name: string) => ({ name, shape: "table" as const });
const card = (name: string, results: string[], isData = false): Card => ({
  name, kind: "sql", grade: null, growth: null, work: null, inputs: [], results: results.map(port),
  knobs: [], look: null, foot: { mark: "", tone: null, text: "" }, isData,
});
const wire = (from: string, to: string): Wire => ({ from, result: "output", to, input: from, label: null });
const cards = [card("data", ["output"], true), card("a", ["one", "two"]), card("b", ["output"]), card("c", ["output"])];
const wires = [wire("data", "a"), wire("a", "b"), wire("b", "c")];

test("a wire can be taken at the connection point of a result, and nowhere else", () => {
  const byName = new Map(cards.map((card) => [card.name, card]));
  const boxes = new Map([["a", { x: 100, y: 40, width: 120, height: 140 }]]);
  const at = (result: string) => resultPoint(byName.get("a")!, boxes.get("a")!, result);
  const { x, y } = at("two");
  assert.deepEqual(startAt({ x: x + 9, y: y - 9 }, byName, boxes, 1), { step: "a", result: "two" });
  assert.deepEqual(startAt(at("one"), byName, boxes, 1), { step: "a", result: "one" });
  assert.equal(startAt({ x: x - 15, y }, byName, boxes, 1), null);
  assert.equal(startAt(inputPoint(byName.get("a")!, boxes.get("a")!, null), byName, boxes, 1), null);
  // Large on the screen, so one can be more exact.
  assert.equal(startAt({ x: x + 9, y }, byName, boxes, 2), null);
});

test("a wire never leads in a circle or into data", () => {
  assert.deepEqual([...needsOf(wires, "b")].sort(), ["a", "b", "data"]);
  assert.deepEqual([...closedTo("b", cards, wires)].sort(), ["a", "b", "data"]);
  assert.deepEqual([...closedTo("a", cards, wires)].sort(), ["a", "data"]);
  // Also if the project has one already.
  assert.deepEqual([...needsOf([wire("a", "b"), wire("b", "a")], "a")].sort(), ["a", "b"]);
});

test("the nearest wire is the one that was clicked", () => {
  const [one, two] = [wires[0]!, wires[1]!];
  const ways: [Wire, { x: number; y: number }[]][] = [
    [one, [{ x: 0, y: 0 }, { x: 200, y: 100 }]],
    [two, [{ x: 0, y: 20 }, { x: 200, y: 120 }]],
  ];
  // Every wire is point symmetric, so it goes through the middle.
  assert.equal(wireAt({ x: 100, y: 52 }, ways, 7), one);
  assert.equal(wireAt({ x: 100, y: 68 }, ways, 7), two);
  assert.equal(wireAt({ x: 100, y: 10 }, ways, 7), null);
  assert.equal(wireAt({ x: 3, y: 1 }, ways, 7), one);
});

test("only what fits is offered as an input", () => {
  const step = (name: string, results: [string, string][]) =>
    ({ name, results: results.map(([name, type]) => ({ name, type })) }) as unknown as Step;
  const state = {
    steps: [
      step("data", [["output", "csv"]]), step("a", [["one", "csv"], ["two", "value"]]),
      step("many", [["output", "choice"]]), step("b", [["output", "table"]]), step("c", [["output", "table"]]),
    ],
    wires: wires.map((wire) => ({ ...wire, answer: null })),
  } as Pick<State, "steps" | "wires">;
  const words = (name: string) => sourcesOf(state, name).map(({ words }) => words);
  assert.deepEqual(words("b"), ["data", "a.one", "a.two", "many: yes", "many: no"]);
  assert.deepEqual(words("data"), ["many: yes", "many: no"]);
});

test("a type that is not in the list stays", () => {
  assert.deepEqual(typesFor(true, "table").map(([type]) => type), ["table", "choice"]);
  assert.equal(typesFor(false, "gpkg").at(-1)?.[0], "gpkg");
  assert.equal(typesFor(false, "csv").length, typesFor(false, null).length);
});

test("names and places are made from what is there", () => {
  assert.equal(nameFor("data/Sales 2026.csv"), "sales_2026");
  assert.equal(nameFor("2026-01 (new).parquet"), "new");
  assert.equal(nameFor("https://example.com/a/rows.csv"), "rows");
  assert.equal(nameFor(""), "");
  assert.equal(codeFor("a", "program", "/home/me/x"), "nodes/a.sh");
  assert.equal(codeFor("a", "program", "C:\\Users\\me"), "nodes/a.ps1");
  assert.equal(codeFor("", "python", "/x"), "nodes/NAME.py");
});
