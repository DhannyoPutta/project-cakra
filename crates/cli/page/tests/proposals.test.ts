// What the page says about the proposals of agents.

import assert from "node:assert/strict";
import { test } from "node:test";
import { listed, uncoded } from "../src/names.ts";
import {
  agoOf, alongWords, changesOf, codeWords, counted, earlierWords, filesOf, halfWords, hasMore, kindOf, marksOf, noRightsWords, quietWords, resultWords, stayWords, stepWords, takenWords, toggled,
  topWords, workWords, type FileOf, type ResultOf, type StepOf, type Waiting, type Weight,
} from "../src/proposals/proposals.ts";
import { differing, EMPTY, type Card, type View } from "../src/views/views.ts";

const waiting = (name: string, steps: string[], is_damaged = false): Waiting => ({ name, id: name, at: 1, steps, is_damaged });
const step = (name: string, more: Partial<StepOf> = {}): StepOf => ({
  name, is: "changed", is_picked: true, is_free: true, needed_by: [], used_by: [], files: [`${name}.sql`],
  work: [null, null], columns_gone: null, columns_new: null, view: null, ...more,
});
const file = (name: string): FileOf => ({ file: name, is_project: name === "cakrawala.toml", is_new: false, lines: [], notes: [] });

test("nobody says of a chart that it changes nothing else, because its step keeps a result for it", () => {
  assert.equal(quietWords(["daily"]), null);
  assert.equal(quietWords(["daily", "views/week.toml"]), "A view and a story run nothing, so they add no weight and no rights. Without the tick, they stay as they are.");
  const chart = quietWords(["charts/cups.toml"])!;
  assert.match(chart, /^A chart runs nothing by itself, but its step then keeps its result on this computer, also if it comes from a database\./);
  assert.doesNotMatch(chart, /no weight|view/);
  assert.match(quietWords(["stories/daily.md", "charts/cups.toml"])!, /^A view and a story .+ A chart runs nothing by itself.+ Without the tick/);
});

test("the line at the top names every proposal that can be read", () => {
  assert.equal(topWords([]), null);
  assert.equal(topWords([waiting("old", [], true)]), null);
  assert.deepEqual(topWords([waiting("robust", ["a"])]), { words: "Your agent proposes a change: robust.", button: "Look at it" });
  assert.equal(topWords([waiting("a", []), waiting("b", []), waiting("c", [])])?.words, "Your agent proposes 3 changes: a, b and c.");
});

test("a card says which proposal would change it", () => {
  const marks = marksOf([waiting("robust", ["a", "b"]), waiting("faster", ["b"])]);
  assert.deepEqual([...marks], [["a", "changed by robust"], ["b", "changed by 2 proposals"]]);
});

test("how long ago is as one would say it", () => {
  const now = new Date(2026, 11, 27, 22, 0);
  const ago = (minutes: number) => agoOf(now.getTime() / 1000 - minutes * 60, now);
  assert.deepEqual([0, 1, 5, 60, 150].map(ago), ["just now", "1 minute ago", "5 minutes ago", "1 hour ago", "2 hours ago"]);
  assert.equal(ago(24 * 60), "at 22:00 yesterday");
  // A clock that was set back.
  assert.equal(ago(-3), "just now");
});

test("the work is one number if it stays the same", () => {
  const weight = (work: string | null, at_least = false): Weight => ({ grade: "light", growth: null, at_least, work, mostly: null });
  assert.equal(workWords(weight("2 MB"), weight("2 MB")), "2 MB of work in both");
  assert.equal(workWords(weight("2 MB"), weight("2 MB", true)), "2 MB of work before, at least 2 MB after");
  assert.equal(workWords(weight(null), weight("2 MB")), "2 MB of work after");
  assert.equal(workWords(weight(null), weight(null)), null);
});

test("a step says what happens to it and who uses it", () => {
  assert.equal(stepWords(step("a", { used_by: ["b", "c"] })), "code changed. `b` and `c` use it");
  assert.equal(stepWords(step("a", { files: [], used_by: ["b"] })), "setup changed. `b` uses it");
  assert.equal(stepWords(step("a", { is: "new" })), "a new step");
  assert.deepEqual(changesOf(step("a", { work: ["2 MB", "3 GB"], columns_gone: ["x"], columns_new: ["y", "z"] })), [
    "2 MB of work before, 3 GB after.", "Without the column `x`.", "With the new columns `y` and `z`.",
  ]);
  assert.deepEqual(changesOf(step("a", { work: ["2 MB", "2 MB"], columns_gone: [], columns_new: [] })), []);
  assert.equal(alongWords(step("a", { needed_by: ["b"] })), "It comes along, because `b` needs it.");
  assert.equal(alongWords(step("a")), null);
});

test("views and stories have words of their own", () => {
  const card = (title: string | null, value = "a"): Card => ({ ...EMPTY, title, value, line: 1, mistake: null });
  const view = (...cards: Card[]): View => ({ name: "week", title: null, version: "", mistake: null, cards });
  const words = (before: View | null, now: View) => stepWords(step("views/week.toml", { view: { before, now } }));
  assert.equal(words(null, view(card("x"))), "a new view with 1 card");
  assert.equal(words(view(card("x")), view(card("x"), card("y"))), "view, 1 new card");
  assert.equal(words(view(card("x"), card("y"), card("z")), view(card("x", "b"))), "view, 1 card changed, 2 cards gone");
  assert.equal(words(view(card("x")), view(card("x"))), "view changed");
  assert.equal(stepWords(step("stories/total.md")), "story changed");
  assert.equal(stepWords(step("stories/total.md", { is: "new" })), "a new story");
  assert.deepEqual(kindOf("stories/con-.md"), { kind: "story", title: "con" });
  assert.deepEqual(kindOf("views/week-.toml"), { kind: "view", title: "week-" });
  assert.equal(counted(["a"]), "1 step");
  assert.equal(counted(["a", "b", "views/week.toml"]), "2 steps and 1 view");
  assert.equal(counted(["views/week.toml", "stories/a.md", "stories/b.md"]), "1 view and 2 stories");
  assert.equal(
    alongWords(step("a", { needed_by: ["b", "views/week.toml", "stories/a.md"] })),
    "It comes along, because `b`, the view `week` and the story of `a` need it.",
  );
});

test("the same cards of two views are left out, and others stand next to each other", () => {
  const card = (title: string | null, value: string): Card => ({ ...EMPTY, title, value, line: 1, mistake: null });
  const [a, b, c, d] = [card("x", "a"), card("x", "b"), card(null, "c"), card(null, "d")];
  assert.deepEqual(differing([a, b], [b, a]), []);
  // Two cards can have one title. The one that stayed is not taken for the earlier one.
  assert.deepEqual(differing([a, b], [b, { ...a, value: "e" }]), [{ before: a, now: { ...a, value: "e" } }]);
  assert.deepEqual(differing([c], [d, a]), [{ before: c, now: d }, { before: null, now: a }]);
  assert.deepEqual(differing([a, c], []), [{ before: a, now: null }, { before: c, now: null }]);
});

test("a result says how it differs in one line", () => {
  const result = (is: string, words = "", more: Partial<ResultOf> = {}): ResultOf =>
    ({ step: "a", result: null, shows: "rows", is, words, notes: [], tone: "note", ...more });
  assert.equal(resultWords(result("same", "The same")), "is the same");
  assert.equal(resultWords(result("other", "a different picture", { shows: "picture" })), "is a different picture");
  assert.equal(resultWords(result("other", "Another kind of result")), "is another kind of result");
  assert.equal(resultWords(result("other", "Not the same")), "is not the same");
  assert.equal(resultWords(result("values", "", { before: "19", now: "18" })), "19 → 18");
  assert.equal(resultWords(result("table", "1 of 7 rows is different")), ": 1 of 7 rows is different");
  assert.equal(resultWords(result("not_compared", "new, so there is nothing to compare")), "is new, so there is nothing to compare");
  assert.equal(resultWords(result("not_compared", "cannot be compared, because it failed")), "cannot be compared, because it failed");
});

test("a table with a single number is a number", () => {
  const rows = [{ key: [], before: ["9"], now: null }, { key: [], before: null, now: ["4"] }];
  const one: ResultOf = { step: "a", result: null, shows: "rows", is: "table", words: "1 of 1 row is new, 1 is gone", notes: [], tone: "note", columns: ["cups"], rows, more: 0, all: [1, 1] };
  assert.equal(resultWords(one), "9 → 4");
  assert(!hasMore(one));
  // Two rows of many are no single number.
  assert(hasMore({ ...one, all: [100, 100] }));
  assert.equal(resultWords({ ...one, all: [100, 100] }), ": 1 of 1 row is new, 1 is gone");
  assert.equal(resultWords({ ...one, columns: ["cups", "day"] }), ": 1 of 1 row is new, 1 is gone");
  // An empty value has no words of its own here.
  assert(hasMore({ ...one, rows: [rows[0]!, { key: [], before: null, now: [null] }] }));
});

test("each changed file stands once, below the first step that brings it", () => {
  const [one, both, project] = [file("a.sql"), file("both.py"), file("cakrawala.toml")];
  const steps = [
    step("off", { is_picked: false, files: ["both.py"] }),
    step("a", { files: ["a.sql", "both.py"] }),
    step("b", { files: ["both.py", "cakrawala.toml"] }),
  ];
  const { of, rest } = filesOf(steps, [one, both, project]);
  assert.deepEqual([...of], [["a", [one, both]], ["b", []]]);
  assert.deepEqual(rest, [project]);
});

test("a click takes a step out or puts it back", () => {
  assert.deepEqual(toggled([], "a"), ["a"]);
  assert.deepEqual(toggled(["b"], "a"), ["b", "a"]);
  assert.deepEqual(toggled(["a", "b"], "a"), ["b"]);
});

test("after taking it, the way back is said", () => {
  const before = { place: "old", command: "cp", files: 1 };
  assert.deepEqual(takenWords({ files: ["a", "b"], new: ["b"], before, earlier: [], is_other: false }), [
    "`a` and `b` changed.", "Your version from before is in `old`.", "To undo this, delete `b`, and copy the rest back:",
  ]);
  assert.deepEqual(takenWords({ files: ["b"], new: ["b"], before: null, earlier: [], is_other: false }), ["`b` changed.", "To undo this, delete `b`."]);
  assert.deepEqual(takenWords({ files: ["a"], new: [], before, earlier: [], is_other: false }).at(-1), "To undo this, copy it back in a terminal:");
});

test("what was left from an interrupted one is said too", () => {
  const one = { files: ["a.sql", "b.sql"], new: ["b.sql"], place: "old", command: "cp" };
  assert.deepEqual(earlierWords(one, false), [
    "`a.sql` and `b.sql` changed already when taking it did not get to its end.",
    "Your version from before that is in `old`.", "To undo that too, delete `b.sql`, and copy the rest back:",
  ]);
  assert.deepEqual(earlierWords({ files: ["a"], new: [], place: "old", command: null }, true), [
    "`a` is still the one of your agent, because taking it did not get to its end.",
    "Your version from before that is in `old`.", "To undo that, copy it back.",
  ]);
});

test("nobody knows the new rights of steps that cannot be taken", () => {
  assert.equal(noRightsWords([step("a", { is_picked: false })]), "Tick a step to see them.");
  assert.equal(noRightsWords([step("a")]), "Nobody knows, because these steps do not fit together.");
  assert.equal(noRightsWords([step("a", { is_picked: false, is_free: false })]), "No step can be taken now.");
});

test("other code of a known program is said", () => {
  assert.equal(codeWords(["a"]), "The code of `a` is different. It runs without another question.");
  assert.equal(codeWords(["a", "b"]), "The code of `a` and `b` is different. They run without another question.");
});

test("a backtick in a name does not end it", () => {
  const text = listed(["a` b `c", "d"]);
  assert.equal(text.split("`").length, 5);
  assert.deepEqual(text.split("`").map(uncoded), ["", "a` b `c", " and ", "d", ""]);
});

test("what was written only in part says how to go on", () => {
  const half = { name: "robust", run: null, changed: ["a"], same: ["b"], new: [], before: "old" };
  assert.match(halfWords(half), /^Taking `robust` did not get to its end: `a` changed, but not `b`\. Take it again/);
  assert.match(halfWords({ ...half, name: "Run-3", run: "3", new: ["a"] }), /^Bringing back run 3 .* Delete `a` then\./);
});

test("files that stay are named, but not hundreds of them", () => {
  assert.equal(stayWords([]), null);
  assert.match(stayWords(["a"])!, /^`a` is not in the proposal, but stays/);
  assert.match(stayWords([..."abcdefg"])!, /^`a`, `b`, `c`, `d`, `e` and 2 more are not/);
});
