import assert from "node:assert/strict";
import { test } from "node:test";
import { clockOf, hasRoom, inputPoint, isCalm, isLongValue, resultPoint, simpleOf, sizeOf, wayOf, type Card } from "../src/canvas/cards.ts";
import { SQUARE } from "../src/canvas/grid.ts";

const table = (name: string) => ({ name, shape: "table" as const });
const card: Card = {
  name: "forecast", kind: "python", grade: { word: "Light", tone: "light" },
  growth: "O(n)", work: { text: "14 MB", isGuess: false },
  inputs: [table("daily")], results: [table("cups"), { name: "busiest", shape: "value" }],
  knobs: [], look: null, foot: { mark: "", tone: null, text: "" },
};

test("a card is a whole number of squares, however long its names are", () => {
  for (const length of [1, 5, 11, 18, 40, 400]) {
    const { width, height } = sizeOf({ ...card, name: "x".repeat(length) });
    assert(width % SQUARE === 0 && height % SQUARE === 0);
    assert(width >= 120 && width <= 260);
  }
});

test("the amount of work has room in the last line, or gives way to how the step stands", () => {
  for (const text of ["58 MB", "~228 MB", "1.5 TB"]) {
    const one = { ...card, name: "a", inputs: [], results: [], work: { text, isGuess: false } };
    assert(hasRoom({ ...one, foot: { mark: "", tone: null, text: "not run yet" } }), text);
    assert(hasRoom({ ...one, foot: { mark: "✓", tone: null, text: "42 rows" } }), text);
    assert(!hasRoom({ ...one, foot: { mark: "✗", tone: null, text: "failed a very long time ago" } }));
    // How it stands changes while it runs, and the card must not jump then.
    const long = { ...one, foot: { mark: "✗", tone: null, text: "failed a very long time ago" } };
    assert.deepEqual(sizeOf(long), sizeOf(one));
  }
});

test("how long it runs, in the words of the terminal", () => {
  assert.deepEqual(
    [0, 1.24, 59.94, 59.96, 60, 125, 3600, 7384].map(clockOf),
    ["0.0 s", "1.2 s", "59.9 s", "1 min 0 s", "1 min 0 s", "2 min 5 s", "1 h 0 min", "2 h 3 min"],
  );
});

test("connection points lie on grid lines, inputs before results", () => {
  const at = { x: 40, y: 100 };
  assert.deepEqual(inputPoint(card, at, "daily"), { x: 40, y: 160 });
  assert.deepEqual(resultPoint(card, at, "cups"), { x: 40 + sizeOf(card).width, y: 180 });
  assert.deepEqual(resultPoint(card, at, "busiest"), { x: 40 + sizeOf(card).width, y: 200 });
});

test("a wire between level points is straight and ends at both", () => {
  const way = wayOf([{ x: 0, y: 60 }, { x: 100, y: 60 }], ARROW);
  assert.equal(way, "M0 60C30 60 70 60 100 60M47 55L53 60L47 65");
});

test("with a card chosen, only the wires of others are calm", () => {
  const wire = (from: string, to: string) => ({ from, result: "output", to, input: null, label: null });
  const [own, next, other] = [wire("daily", "forecast"), wire("sales", "daily"), wire("sales", "chart-days")];
  const calm = (chosen: string | null, picked: typeof own | null) => [own, next, other].map((one) => isCalm(one, chosen, picked));
  assert.deepEqual(calm(null, null), [false, false, false]);
  assert.deepEqual(calm("daily", null), [false, false, true]);
  // One that somebody clicked is what they look at.
  assert.deepEqual(calm("daily", other), [false, false, false]);
  assert.deepEqual(calm("chart-days", null), [true, true, false]);
});

test("far away, a name is as large as fits into its card, and only a very long one is cut", () => {
  const SIZES = { name: 38, word: 28, title: 32, least: 24 };
  const named = (name: string, more: Partial<Card> = {}) => {
    const one = { ...card, name, ...more };
    return { ...simpleOf(one, SIZES), ...sizeOf(one) };
  };
  assert.deepEqual([named("a").name, named("a").isLong], [38, false]);
  const [short, long] = [named("shopping"), named("x".repeat(40))];
  assert(short.name > SIZES.least && short.name < SIZES.name && !short.isLong, JSON.stringify(short));
  assert.deepEqual([long.name, long.isLong], [SIZES.least, true]);
  for (const grade of ["Light", "\u25b2 Extreme", "Unknown"]) {
    const { name, word, width, height } = named("a", { grade: { word: grade, tone: "note" }, inputs: [], growth: null, work: null });
    assert(word * grade.length * 0.5 < width && name + word < height, grade);
  }
  // Those words need two lines on a small card.
  const wrong = named("a", { isWrong: true, inputs: [], results: [table("cups")] });
  assert(1.1 * (wrong.name + 2 * wrong.word) <= wrong.height && wrong.word >= 18, JSON.stringify(wrong));
  // The title of a chart stands above its picture.
  const chart = (kind: string) => simpleOf({ ...card, kind, chart: { width: 300, height: 200 } }, SIZES);
  assert.deepEqual([chart("Next week").name, chart("Next week").isLong], [32, false]);
  assert.deepEqual([chart("x".repeat(60)).name, chart("x".repeat(60)).isLong], [24, true]);
});

const ARROW = { length: 6, width: 10 };

test("the arrow lies on the wire and points where the data goes", () => {
  const ends = [
    [{ x: 0, y: 0 }, { x: 200, y: 300 }], [{ x: 0, y: 300 }, { x: 200, y: 0 }],
    [{ x: 0, y: 0 }, { x: 60, y: 200 }],
  ] as const;
  for (const [from, to] of ends) {
    const numbers = wayOf([from, to], ARROW).split("M")[2]!.split(/[ L]/).map(Number);
    const [x1, y1, tipX, tipY, x2, y2] = numbers as [number, number, number, number, number, number];
    const [backX, backY] = [(x1 + x2) / 2, (y1 + y2) / 2];
    assert((tipX - backX) * (to.x - from.x) > 0 && (tipY - backY) * (to.y - from.y) > 0);
    const [midX, midY] = [(tipX + backX) / 2, (tipY + backY) / 2];
    assert(Math.hypot(midX - (from.x + to.x) / 2, midY - (from.y + to.y) / 2) < 0.1);
  }
});

test("a large number has air around it on its card, and is not cut", () => {
  const total = (value: string): Card => ({ ...card, name: "total", inputs: [table("visits")], results: [table("output")], knobs: [], look: { value, isOld: false } });
  const { width } = sizeOf(total("69,511,954,813"));
  assert.equal(width, 11 * SQUARE);
  assert(!isLongValue("69,511,954,813", width));
  assert(!isLongValue("-9,069,511,954,813", sizeOf(total("-9,069,511,954,813")).width));
});
