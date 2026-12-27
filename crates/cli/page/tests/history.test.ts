// What the page says about earlier runs.

import assert from "node:assert/strict";
import { test } from "node:test";
import {
  backWords, byDay, howItWent, isAllSame, joined, longer, roomWords, whenOf, whyNothingThen,
  type Back, type List, type Past, type Row,
} from "../src/history/history.ts";
import { nameOf } from "../src/compare/different.ts";
import type { Standing } from "../src/state.ts";

const NOW = new Date(2026, 11, 27, 22, 0);
const at = (...parts: [number, number, number, number, number]) => new Date(...parts).getTime() / 1000;
const past = (id: number, time = at(2026, 11, 27, 15, 41)): Past =>
  ({ id, at: time, took: "4 s", grade: "light", has_star: false, is_kept: false });
const row = (id: number, time?: number): Row => ({ ...past(id, time), is_now: false, changes: [], bad: [], values: [] });
const room = { taken: "2 MB", stars: null, limit: "5 GB", is_over: false };
const list = (ids: number[], has_more = false): List =>
  ({ runs: ids.map((id) => row(id)), has_more, count: 9, was_cleared: false, is_whole: true, room });
const ids = ({ runs }: List) => runs.map(({ id }) => id);

test("a time says the day as one would say it", () => {
  assert.equal(whenOf(at(2026, 11, 27, 0, 5), NOW).whole, "00:05 today");
  assert.equal(whenOf(at(2026, 11, 27, 0, 5), NOW).short, "00:05");
  assert.equal(whenOf(at(2026, 11, 26, 23, 59), NOW).whole, "23:59 yesterday");
  assert.equal(whenOf(at(2026, 11, 20, 9, 7), NOW).whole, "09:07 on 20 December");
  assert.equal(whenOf(at(2025, 11, 20, 9, 7), NOW).short, "09:07 on 20 December 2025");
});

test("runs stand under their day", () => {
  const days = byDay([row(3), row(2, at(2026, 11, 26, 9, 0)), row(1, at(2026, 11, 26, 8, 0))], NOW);
  assert.deepEqual(days.map(({ day, runs }) => [day, runs.map(({ id }) => id)]), [["Today", [3]], ["Yesterday", [2, 1]]]);
});

test("older runs that are shown stay when newer ones come", () => {
  const old = longer(list([5, 4], true), list([3, 2], true));
  assert.deepEqual(ids(old), [5, 4, 3, 2]);
  const next = joined(old, list([6, 5], true));
  assert.deepEqual(ids(next), [6, 5, 4, 3, 2]);
  assert.equal(next.has_more, true);
  // So many are new that nobody knows what is between them.
  assert.deepEqual(ids(joined(old, list([9, 8], true))), [9, 8]);
  assert.deepEqual(ids(joined(old, list([1]))), [1]);
  assert.deepEqual(ids(joined(null, list([2, 1]))), [2, 1]);
});

test("the room says what is there and what may be", () => {
  const words = (more: object) => roomWords({ count: 3, room: { ...room, ...more } });
  assert.equal(words({}), "3 runs, 2 MB of 5 GB");
  assert.equal(words({ stars: "1 MB" }), "3 runs, 2 MB of 5 GB, 1 MB of it for runs with a star");
  assert.equal(words({ limit: null }), "3 runs, 2 MB, without a limit");
});

test("a step says how it went", () => {
  const standing = (is: Standing["is"], word: string, more: string): Standing => ({ is, word, more });
  assert.equal(howItWent(standing("up_to_date", "done", "4 s")), "It ran and took 4 s.");
  assert.equal(howItWent(standing("up_to_date", "unchanged", "")), "Its earlier result still fit, so it did not run.");
  assert.equal(howItWent(standing("failed", "failed", "after 2 s")), "Failed: after 2 s.");
  assert.equal(howItWent(standing("inside", "", "runs inside total")), "It runs inside total, so it had no result of its own.");
  const gone = whyNothingThen({ standing: standing("up_to_date", "done", "4 s"), results: [] });
  assert.equal(gone, "The history does not keep this result any more.");
});

const back: Back = {
  id: "x", run: past(1), changed: [], new: [], cards: 0, stays: [], missing: [], fits: null, is_empty: false,
};

test("bringing back says all that will be different", () => {
  const fits = "3 saved results fit again, so nothing has to run";
  assert.deepEqual(backWords({ ...back, changed: ["a.sql"], fits }), [
    "`a.sql` gets its old text. 3 saved results fit again, so nothing has to run.",
  ]);
  assert.deepEqual(backWords({ ...back, changed: ["a", "b", "c"], new: ["d"], cards: 2, stays: ["e"], missing: ["f", "g"] }), [
    "`a`, `b` and `c` get their old texts. `d` is not there now and comes back. The cards go back to where they were.",
    "`e` is newer than this run and stays.",
    "`f` and `g` are not in the history, so they stay as they are.",
  ]);
  assert.match(backWords({ ...back, is_empty: true })[0]!, /nothing to bring back/);
});

test("the same project gives nothing to compare", () => {
  const value = { step: "a", result: "output", before: "1", now: "1", is_same: true };
  const same = { files: [], results: [], values: [value], has_mistakes: false };
  assert(isAllSame(same));
  assert(!isAllSame({ ...same, values: [{ ...value, now: "2", is_same: false }] }));
  assert.equal(nameOf({ step: "a", result: null }), "a");
  assert.equal(nameOf({ step: "a", result: "best" }), "a.best");
});
