import assert from "node:assert/strict";
import { test } from "node:test";
import { inputPoint, resultPoint, sizeOf, wayOf, type Card } from "../src/canvas/cards.ts";
import { SQUARE } from "../src/canvas/grid.ts";

const table = (name: string) => ({ name, shape: "table" as const });
const card: Card = {
  name: "forecast", kind: "python", grade: { word: "Light", tone: "light" },
  inputs: [table("daily")], results: [table("cups"), { name: "busiest", shape: "value" }],
  look: null, foot: { mark: "", tone: null, text: "" },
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
  const way = wayOf({ x: 0, y: 60 }, { x: 100, y: 60 }, ARROW);
  assert.equal(way, "M0 60C30 60 70 60 100 60M47 55L53 60L47 65");
});

const ARROW = { length: 6, width: 10 };

test("the arrow lies on the wire and points where the data goes", () => {
  const ends = [
    [{ x: 0, y: 0 }, { x: 200, y: 300 }], [{ x: 0, y: 300 }, { x: 200, y: 0 }],
    [{ x: 0, y: 0 }, { x: 60, y: 200 }],
  ] as const;
  for (const [from, to] of ends) {
    const numbers = wayOf(from, to, ARROW).split("M")[2]!.split(/[ L]/).map(Number);
    const [x1, y1, tipX, tipY, x2, y2] = numbers as [number, number, number, number, number, number];
    const [backX, backY] = [(x1 + x2) / 2, (y1 + y2) / 2];
    assert((tipX - backX) * (to.x - from.x) > 0 && (tipY - backY) * (to.y - from.y) > 0);
    const [midX, midY] = [(tipX + backX) / 2, (tipY + backY) / 2];
    assert(Math.hypot(midX - (from.x + to.x) / 2, midY - (from.y + to.y) / 2) < 0.1);
  }
});
