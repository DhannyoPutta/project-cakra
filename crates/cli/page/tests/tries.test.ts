import assert from "node:assert/strict";
import { mock, test } from "node:test";
import { footOf, needsClick, Typed, weightOf, wrongOf, type Ran, type Text, type Try } from "../src/scratch/tries.ts";

const ran: Ran = {
  id: 1, is_current: true, seconds: 0.1, has_rows: true, rows: 7, pictures: 0, text: null, printed: "", mistake: null,
};
const light: Try = {
  id: 1, language: "sql", text: "FROM daily", edit: 1, is_known: true, reads: ["daily"],
  weight: { words: "light", grade: "light", bytes: 3100, work: "3.1 kB", mostly: null, by: "plan" },
  unknown: null, mistake: null, needs: null, question: null, asks: null, is_light: true, is_running: false,
  seconds: null, ran,
};

test("what is typed is sent once, a moment after the last key, and never twice at the same time", async () => {
  mock.timers.enable({ apis: ["setTimeout"] });
  try {
    const sent: Text[] = [];
    let let_go = () => {};
    const typed = new Typed(light, async (text) => {
      sent.push(text);
      await new Promise<void>((done) => (let_go = done));
      return { edit: sent.length + 1 };
    });
    typed.type("FROM d");
    mock.timers.tick(399);
    typed.type("FROM da");
    mock.timers.tick(399);
    assert.equal(sent.length, 0);
    mock.timers.tick(1);
    assert.deepEqual(sent, [{ language: "sql", text: "FROM da" }]);
    // One more key while that is on its way.
    typed.type("FROM day");
    const done = typed.flush();
    assert.equal(sent.length, 1);
    let_go();
    for (let i = 0; i < 9; i += 1) await Promise.resolve();
    assert.equal(sent[1]?.text, "FROM day");
    assert.equal(typed.isUnsaved, true);
    let_go();
    assert.equal(await done, true);
    assert.equal(typed.isUnsaved, false);
    // An answer to what was there before says nothing about this.
    assert.equal(typed.isMeant({ ...light, edit: 2 }), false);
    assert.equal(typed.isMeant({ ...light, edit: 3 }), true);
  } finally {
    mock.timers.reset();
  }
});

test("what could not be sent stays, and goes with the next one", async () => {
  let isGone = true;
  const typed = new Typed(light, async () => {
    if (isGone) throw new Error("gone");
    return { edit: 2 };
  });
  typed.type("FROM x");
  assert.equal(await typed.flush(), false);
  assert.deepEqual([typed.text, typed.trouble, typed.isUnsaved], ["FROM x", "gone", true]);
  isGone = false;
  assert.equal(await typed.flush(), true);
  assert.equal(typed.trouble, null);
});

test("what another window typed comes here too, but never over something newer", () => {
  const typed = new Typed(light, async () => ({ edit: 9 }));
  assert.equal(typed.meet({ ...light, text: "FROM other", edit: 2 }), true);
  assert.equal(typed.text, "FROM other");
  assert.equal(typed.meet({ ...light, text: "FROM old", edit: 1 }), false);
  typed.type("FROM mine");
  assert.equal(typed.meet({ ...light, text: "FROM other", edit: 3 }), false);
  assert.equal(typed.text, "FROM mine");
  void typed.flush();
});

test("light SQL needs no click, and everything else does", () => {
  assert.equal(needsClick(light, true), false);
  assert.equal(needsClick(light, false), true);
  assert.equal(needsClick({ ...light, language: "python" }, true), true);
  assert.equal(needsClick({ ...light, is_light: false }, true), true);
  assert.equal(needsClick({ ...light, text: " \n" }, false), false);
  // It cannot run, so nobody has to click.
  const wrong = { ...light, mistake: { line: 1, message: "no" }, is_light: false };
  assert.equal(needsClick({ ...wrong, weight: null }, false), false);
  assert.equal(needsClick({ ...light, needs: "daily" }, false), false);
  // It ran and took too much, and can have more room now.
  assert.equal(needsClick(wrong, true), true);
  // It answers in a moment, or somebody stopped it.
  assert.equal(needsClick({ ...light, ran: null, seconds: 0.1 }, true), false);
  assert.equal(needsClick({ ...light, ran: null }, true), true);
  // Nobody knows yet, so there is no button that goes away again.
  assert.equal(needsClick({ ...light, is_known: false, is_light: false }, true), false);
});

test("below a try stands what it reads and what became of it", () => {
  assert.equal(footOf(light, true), "Reads `daily`. 7 rows, not saved.");
  const both = { ...light, reads: ["daily", "forecast.cups"] };
  assert.equal(footOf({ ...both, ran: null }, true), "Reads `daily` and `forecast.cups`. Has not run yet.");
  assert.equal(footOf({ ...light, reads: [], ran: { ...ran, rows: null } }, true), "Not saved.");
  assert.equal(footOf({ ...light, ran: { ...ran, is_current: false } }, true), "Reads `daily`. This result is from before your last change.");
  assert.equal(footOf({ ...light, needs: "daily" }, true), "Run `daily` first. It has no result yet.");
  assert.equal(footOf({ ...light, text: "" }, true), "Write SQL, and use any step by its name.");
});

test("its weight has the words of the cards", () => {
  assert.deepEqual(weightOf(light), { word: "Light", tone: "light", rest: ", 3.1 kB of work" });
  assert.deepEqual(weightOf({ ...light, language: "python", weight: null }), { word: "weight unknown", tone: "note", rest: "" });
  assert.equal(weightOf({ ...light, text: "" }), null);
});

test("a mistake says its line once", () => {
  assert.equal(wrongOf({ line: 2, message: "no `x`" }), "Line 2: no `x`");
  assert.equal(wrongOf({ line: 2, message: "Line 2: best\nNameError" }), "Line 2: best\nNameError");
  assert.equal(wrongOf({ line: null, message: "no" }), "no");
});
