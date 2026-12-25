import assert from "node:assert/strict";
import { test } from "node:test";
import { inputPoint, resultPoint, sizeOf, wayOf, type Card } from "../src/canvas/cards.ts";
import { SQUARE } from "../src/canvas/grid.ts";

const table = (name: string) => ({ name, shape: "table" as const });
const card: Card = {
  name: "forecast", kind: "python", grade: { word: "Light", tone: "light" },
  inputs: [table("daily")], results: [table("cups"), { name: "busiest", shape: "value" }],
  look: null, foot: "",
};

test("a card is a whole number of squares, however long its names are", () => {
  for (const length of [1, 5, 11, 18, 40, 400]) {
    const { width, height } = sizeOf({ ...card, name: "x".repeat(length) });
    assert(width % SQUARE === 0 && height % SQUARE === 0);
    assert(width >= 120 && width <= 260);
  }
});

test("connection points lie on grid lines, inputs before results", () => {
  const at = { x: 40, y: 100 };
  assert.deepEqual(inputPoint(card, at, "daily"), { x: 40, y: 160 });
  assert.deepEqual(resultPoint(card, at, "cups"), { x: 40 + sizeOf(card).width, y: 180 });
  assert.deepEqual(resultPoint(card, at, "busiest"), { x: 40 + sizeOf(card).width, y: 200 });
});

test("a wire between level points is straight and ends at both", () => {
  assert.equal(wayOf({ x: 0, y: 60 }, { x: 100, y: 60 }), "M0 60C30 60 70 60 100 60");
});
