import assert from "node:assert/strict";
import { test } from "node:test";
import { BANDS, marksOf } from "../src/scale.ts";
import type { Grade, Step } from "../src/state.ts";
import { cafeState } from "./cafe.ts";

const step = (name: string, bytes: number, grade: Grade, by: "plan" | "guess" = "plan"): Step => ({
  ...cafeState().steps![0]!,
  name,
  weight: { words: grade, grade, bytes, work: "some", mostly: null, by },
});

test("the grades fill the whole line", () => {
  assert.deepEqual(BANDS.map(({ grade }) => grade), ["light", "medium", "heavy", "extreme"]);
  assert(Math.abs(BANDS.reduce((sum, { width }) => sum + width, 0) - 100) < 1e-9);
});

test("a mark stands in the part of its grade, also at its very beginning", () => {
  const begins = [0, 1e9, 1e11, 1e13];
  const marks = marksOf(BANDS.map(({ grade }, i) => step(grade, begins[i]!, grade)), null);
  let from = 0;
  for (const [i, { width }] of BANDS.entries()) {
    assert(Math.abs(marks[i]!.at - from) < 1e-9, `${marks[i]!.name} at ${marks[i]!.at}, not ${from}`);
    from += width;
  }
});

test("a mark never leaves the line", () => {
  const marks = marksOf([step("none", 0, "light"), step("huge", 1e30, "extreme")], null);
  assert.deepEqual(marks.map(({ at }) => at), [0, 100]);
});

test("a guess is known as one, and the heaviest lies on top", () => {
  const steps = [step("big", 1e12, "heavy", "guess"), step("small", 1e4, "light")];
  const marks = marksOf([...steps, { ...steps[0]!, name: "unknown", weight: null }], "big");
  assert.deepEqual(marks.map(({ name, isGuess, isHeaviest }) => [name, isGuess, isHeaviest]), [
    ["small", false, false],
    ["big", true, true],
  ]);
});
