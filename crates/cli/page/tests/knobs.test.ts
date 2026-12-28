// Values that can be changed on a card: what an arrow makes of them, and the room they take.

import assert from "node:assert/strict";
import { test } from "node:test";
import {
  changedWords, foldOf, foldWords, heightOfLines, resultPoint, signsOf, sizeOf, topOfKnobs, type Card,
} from "../src/canvas/cards.ts";
import { SQUARE } from "../src/canvas/grid.ts";
import { hintOf, isSame, shownOf, stepped, withValue, type Knob } from "../src/knobs/knobs.ts";

const knob = (takes: Knob["takes"], usual: string | null, value = usual): Knob => ({
  name: "days", takes, options: takes === "one_of" ? ["mean", "median"] : null, value, usual,
  is_set: value !== usual, can_go_back: usual !== null, is_extra: false,
});

test("an arrow goes by the last digit of what the code says", () => {
  const all: [Knob, number, string][] = [
    [knob("whole", "7"), 1, "8"],
    [knob("whole", "7"), -10, "-3"],
    [knob("whole", "0"), -1, "-1"],
    // Larger than a number of the page can be.
    [knob("whole", "9007199254740993"), 1, "9007199254740994"],
    [knob("number", "0.1"), 1, "0.2"],
    [knob("number", "0.1", "0.2"), 1, "0.3"],
    [knob("number", "0.1"), -1, "0.0"],
    [knob("number", "0.25"), 1, "0.26"],
    [knob("number", "0.1", "0.25"), 1, "0.35"],
    [knob("number", "10.0"), 1, "11"],
    [knob("number", "1e-05"), 1, "0.00002"],
    [knob("number", "1e3"), 1, "1001"],
    [knob("number", "-0.1"), 1, "0.0"],
    [knob("number", null), 1, "1"],
    [knob("number", null, "2.50"), 1, "2.6"],
    // Nothing that somebody typed is thrown away.
    [knob("number", "1", "abc"), 1, "abc"],
  ];
  for (const [one, steps, expected] of all) {
    assert.equal(stepped(one, steps), expected, `${one.value} ${steps}`);
  }
});

test("a value that the code says anyway is not one that somebody chose", () => {
  const number = knob("number", "7.0");
  assert.deepEqual(withValue(withValue(number, "8"), "7"), number);
  assert.deepEqual(withValue(withValue(number, "8"), null), number);
  assert.equal(withValue(number, "8").is_set, true);
  // If the code gives it none, the project file always has it.
  assert.equal(withValue(knob("whole", null, "7"), "7").is_set, true);
  assert(isSame(number, "0.10", "0.1") && !isSame(number, "", "0") && !isSame(knob("text", "7"), "7", "7.0"));
});

test("under the pointer it says what the code says", () => {
  assert.equal(hintOf(knob("whole", "7")), "days: as the code says");
  assert.equal(hintOf(knob("whole", "7", "9")), "days: the code says 7");
  assert.equal(hintOf(knob("switch", "false", "true")), "days: the code says off");
  assert.equal(hintOf(knob("text", "", "x")), "days: the code says an empty text");
});

const card: Card = {
  name: "a", kind: "python", grade: null, growth: null, work: null,
  inputs: [{ name: "in", shape: "table" }], results: [{ name: "output", shape: "table" }],
  knobs: [], look: null, foot: { mark: "", tone: null, text: "" },
};

test("a card with values is a whole number of squares, folded and open, and its connection points stay", () => {
  const at = { x: 0, y: 0 };
  for (const many of [0, 1, 2, 4, 10, 11, 40]) {
    const knobs = Array.from({ length: many }, (_, i) => ({ ...knob("whole", "7"), name: `n${i}` }));
    const flat = { ...card, knobs };
    const open = { ...flat, isOpen: true };
    for (const one of [flat, open]) {
      const { width, height } = sizeOf(one);
      assert(width % SQUARE === 0 && height % SQUARE === 0);
      assert.equal(resultPoint(one, at, "output").y, resultPoint(card, at, "output").y);
    }
    // No card beside it moves when it opens.
    assert.equal(sizeOf(open).width, sizeOf(flat).width);
    assert.equal(sizeOf(flat).height, sizeOf(card).height + (many === 0 ? 0 : 2 * SQUARE));
    assert.equal(shownOf(knobs).shown.length, Math.min(10, many));
    const fold = foldOf(flat);
    assert.equal(fold === null, many === 0);
    if (!fold) continue;
    const last = 27;
    assert.equal(fold.top + fold.height, sizeOf(flat).height - last);
    const below = sizeOf(open).height - last - topOfKnobs(open) - heightOfLines(knobs);
    assert(topOfKnobs(open) >= fold.top + fold.height + 2 && below >= 10, `${many}: ${below}`);
  }
  const long = { ...knob("text", "x".repeat(400)), name: "y".repeat(400) };
  assert.equal(sizeOf({ ...card, knobs: [long] }).width, 300);
});

test("a folded card has no signs of its values, and says how many there are", () => {
  const flat = { ...card, knobs: [knob("whole", "7"), knob("one_of", "mean")] };
  assert.deepEqual(signsOf(card), []);
  assert.deepEqual(signsOf(flat).map(({ is }) => is), ["folded"]);
  assert.deepEqual(signsOf({ ...flat, isOpen: true }).map(({ is }) => is), ["open", "less", "greater", "hide"]);
  assert.equal(foldWords(flat.knobs), "2 settings");
  assert.equal(foldWords([knob("whole", "7")]), "1 setting");
  assert.equal(changedWords(0), "");
  assert.equal(changedWords(1), "1 changed");
});
