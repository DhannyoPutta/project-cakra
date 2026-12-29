// The days of the calendar.

import assert from "node:assert/strict";
import { test } from "node:test";
import { clicked, dayIn, dayWords, inMonth, monthAfter, moved, weeksOf } from "../src/parts/days.ts";

test("a day is found at the beginning of a text, if there is such a day", () => {
  assert.equal(dayIn("2026-03-31"), "2026-03-31");
  assert.equal(dayIn(" 2026-03-31 08:15"), "2026-03-31");
  for (const wrong of ["", "2026-03", "2026-02-30", "2026-13-01", "soon"]) assert.equal(dayIn(wrong), null, wrong);
});

test("days and months go on over the end of a year", () => {
  assert.equal(moved("2026-12-31", 1), "2027-01-01");
  assert.equal(moved("2024-03-01", -1), "2024-02-29");
  assert.deepEqual([monthAfter("2026-12", 1), monthAfter("2026-01", -1), monthAfter("0099-12", 1)], ["2027-01", "2025-12", "0100-01"]);
  assert.equal(inMonth("2026-01-31", "2026-02"), "2026-02-28");
  assert.equal(inMonth("2026-01-12", "2026-02"), "2026-02-12");
});

test("a month is shown in whole weeks from Monday on", () => {
  const january = weeksOf("2027-01");
  assert.deepEqual([january[0], january.at(-1), january.length], ["2026-12-28", "2027-01-31", 35]);
  // It begins on a Monday and has 28 days.
  assert.equal(weeksOf("2027-02").length, 28);
  assert.equal(dayWords("2027-01-05"), "5 January 2027");
});

test("the first click begins, the second one ends, and one before that begins anew", () => {
  const first = clicked({ from: null, to: null }, "2027-01-12");
  assert.deepEqual(first, { from: "2027-01-12", to: null });
  assert.deepEqual(clicked(first, "2027-01-16"), { from: "2027-01-12", to: "2027-01-16" });
  assert.deepEqual(clicked(first, "2027-01-10"), { from: "2027-01-10", to: null });
  assert.deepEqual(clicked({ from: "2027-01-12", to: "2027-01-16" }, "2027-01-14"), { from: "2027-01-14", to: null });
  // Only the end was typed.
  assert.deepEqual(clicked({ from: null, to: "2027-01-16" }, "2027-01-14"), { from: "2027-01-14", to: null });
});
