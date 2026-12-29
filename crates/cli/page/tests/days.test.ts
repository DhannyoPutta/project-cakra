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

test("the calendar ends at the first and the last day that has a name of its own", () => {
  assert.deepEqual([moved("9999-12-31", 1), moved("9999-12-30", 7), moved("0001-01-01", -1)], ["9999-12-31", "9999-12-31", "0001-01-01"]);
  assert.deepEqual([monthAfter("9999-12", 1), monthAfter("0001-01", -1), monthAfter("9999-11", 1)], ["9999-12", "0001-01", "9999-12"]);
  assert.deepEqual([inMonth("9999-12-31", "9999-12"), inMonth("9999-12-31", "9999-11")], ["9999-12-31", "9999-11-30"]);
  for (const [month, days] of [["9999-12", 31], ["0001-01", 31]] as const) {
    const all = weeksOf(month);
    assert.equal(all.filter((day) => day.startsWith(month)).length, days);
    assert.equal(new Set(all).size, all.length);
    assert(all.every((day) => dayIn(day) === day), String(all));
  }
  // No calendar has a year 0.
  assert.equal(dayIn("0000-05-05"), null);
});

test("a month is shown in whole weeks from Monday on", () => {
  const january = weeksOf("2027-01");
  assert.deepEqual([january[0], january.at(-1), january.length], ["2026-12-28", "2027-01-31", 35]);
  // It begins on a Monday and has 28 days.
  assert.equal(weeksOf("2027-02").length, 28);
  assert.equal(dayWords("2027-01-05"), "5 January 2027");
});

test("a click changes one end, and the next click the other one", () => {
  const first = clicked({ from: null, to: null }, "2027-01-12", null);
  assert.deepEqual(first, { from: "2027-01-12", to: null });
  assert.deepEqual(clicked(first, "2027-01-16", "2027-01-12"), { from: "2027-01-12", to: "2027-01-16" });
  // A first day alone waits for the last one, also if it was typed.
  assert.deepEqual(clicked(first, "2027-01-16", null), { from: "2027-01-12", to: "2027-01-16" });
  assert.deepEqual(clicked(first, "2027-01-10", "2027-01-12"), { from: "2027-01-10", to: null });
  const both = { from: "2027-01-12", to: "2027-01-16" };
  assert.deepEqual(clicked(both, "2027-01-14", null), { from: "2027-01-14", to: "2027-01-16" });
  assert.deepEqual(clicked({ ...both, from: "2027-01-13" }, "2027-01-15", "2027-01-13"), { from: "2027-01-13", to: "2027-01-15" });
  // Only the last one was typed.
  assert.deepEqual(clicked({ from: null, to: "2027-01-16" }, "2027-01-14", null), { from: "2027-01-14", to: "2027-01-16" });
});

test("a range never turns around: the day begins it, and a last one before that goes", () => {
  const both = { from: "2027-01-12", to: "2027-01-16" };
  assert.deepEqual(clicked(both, "2027-01-20", null), { from: "2027-01-20", to: null });
  assert.deepEqual(clicked({ from: null, to: "2027-01-16" }, "2027-01-20", null), { from: "2027-01-20", to: null });
  assert.deepEqual(clicked(both, "2027-01-10", "2027-01-12"), { from: "2027-01-10", to: "2027-01-16" });
});
