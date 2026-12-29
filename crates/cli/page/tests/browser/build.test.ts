// New steps, wires and the Setup tab.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { after, before, test } from "node:test";
import { browsers, nap, type Browser } from "./browser.ts";
import { chooseWords, click, still, tab, text, until } from "./hands.ts";
import { changeSteps, codeOf, linesOf, putBack, serveProject, writeCode, type Served } from "./project.ts";

type At = { x: number; y: number };

const type = async (browser: Browser, words: string) => {
  for (const letter of words) await browser.key(letter);
};
const card = (name: string) => `[data-card="${name}"]`;
const is = (selector: string) => `document.querySelector(${JSON.stringify(selector)})`;

for (const { name, start } of browsers) {
  let browser: Browser;
  let served: Served;
  before(async () => {
    served = await serveProject("BUILD");
    browser = await start();
    await putBack(served.address);
    await browser.open("about:blank", 1440, 1000);
    await browser.open(served.address, 1440, 1000);
    await until(browser, is(card("told")));
    await nap(300);
  });
  after(async () => {
    await browser.close();
    served.close();
  });

  const middleOf = (selector: string) =>
    browser.js<At>(`(({ x, y, width, height }) => ({ x: x + width / 2, y: y + height / 2 }))(${is(selector)}.getBoundingClientRect())`);
  /** The connection point of the only result of a card. */
  const outOf = (step: string) =>
    browser.js<At>(`(() => {
      const [card, port] = [${is(card(step))}, ${is(`${card(step)} .port.out`)}].map((one) => one.getBoundingClientRect());
      return { x: card.right, y: port.y + port.height / 2 };
    })()`);
  const drag = async (from: At, to: At) => {
    await browser.mouse("move", from.x, from.y);
    await browser.mouse("down", from.x, from.y);
    for (let i = 1; i <= 5; i += 1) {
      await browser.mouse("move", from.x + ((to.x - from.x) * i) / 5, from.y + ((to.y - from.y) * i) / 5);
    }
  };
  const pull = async (from: At, to: At) => {
    await drag(from, to);
    await browser.mouse("up", to.x, to.y);
  };
  /** An empty place, not at the edge, where the board would move. */
  const emptyPlace = () =>
    browser.js<At>(`(() => {
      const board = ${is(".canvas")}.getBoundingClientRect();
      const cards = [...document.querySelectorAll("[data-card]")].map((card) => card.getBoundingClientRect());
      for (let y = board.bottom - 150; y > board.top + 50; y -= 15) for (let x = board.left + 60; x < board.right - 320; x += 20) {
        // There is room for the new card too.
        if (!cards.some((card) => x + 190 > card.left && x < card.right + 40 && y + 120 > card.top && y - 90 < card.bottom)) return { x, y };
      }
    })()`);
  const lines = async (step: string, isSo: (text: string) => boolean) => {
    for (let tries = 0; ; tries += 1) {
      const now = await linesOf(served.address, step);
      if (isSo(now)) return now;
      assert(tries < 100, now);
      await nap(50);
    }
  };
  const wire = (from: string, to: string) =>
    `[...document.querySelectorAll(${JSON.stringify(`${card(to)} .port.in`)})].some((port) => port.textContent === ${JSON.stringify(from)})`;
  const choose = (label: string, words: string) => chooseWords(browser, `[role="combobox"][aria-label="${label}"]`, words);
  const replace = async (label: string, words: string) => {
    await browser.js(`(() => { const one = ${is(`input[aria-label="${label}"]`)}; one.focus(); one.select(); })()`);
    await type(browser, words);
    await browser.key("Enter");
  };
  /** The message at the bottom that says something. */
  const toast = is(".project .part-toast:not([data-empty])");
  const UNDO = ".part-toast [data-kind=plain]";
  const press = (words: string) =>
    browser.js(`[...document.querySelectorAll("button")].find((button) => button.textContent === ${JSON.stringify(words)} && button.offsetParent).click()`);

  test(`${name}: cards stay under the pointer when a warning comes`, async () => {
    const placeOf = (step: string) =>
      browser.js<At>(`(({ x, y }) => ({ x, y }))(${is(card(step))}.getBoundingClientRect())`);
    const top = () => browser.js<number>(`${is(".glass")}.getBoundingClientRect().y`);
    const stays = async (what: string, before: At, step: string) => {
      // Whatever moves on its way there has arrived.
      await nap(400);
      const now = await placeOf(step);
      assert(Math.hypot(now.x - before.x, now.y - before.y) < 1, `${what}: ${JSON.stringify({ before, now })}`);
    };
    for (const isMoved of [false, true]) {
      if (isMoved) {
        const { x, y } = await emptyPlace();
        await browser.mouse("move", x, y);
        await browser.mouse("down", x, y);
        await browser.mouse("move", x - 40, y - 25);
        await browser.mouse("up", x - 40, y - 25);
        await nap(400);
      }
      const [before, edge] = [await placeOf("first"), await top()];
      await writeCode(served.address, "second", "SELECT 1 AS n\n");
      await until(browser, `document.body.textContent.includes("does not use it yet")`);
      await stays("a warning", before, "first");
      assert.notEqual(await top(), edge, "the warning takes no room, so this tests nothing");
      await writeCode(served.address, "second", "SELECT n + 1 AS n FROM first\n");
      await until(browser, `!document.body.textContent.includes("does not use it yet")`);
      await stays("no warning", before, "first");
    }
  });

  test(`${name}: a wire that ends in an empty place makes a new step`, async () => {
    const place = await emptyPlace();
    await pull(await outOf("first"), place);
    await until(browser, `document.activeElement?.matches(".on-board input")`);
    // The wire waits there too.
    assert.equal(await browser.js(`document.querySelectorAll(".wires.pulled path").length`), 1);
    await type(browser, "By Week");
    assert.equal(await browser.js(`document.activeElement.value`), "by_week");
    assert.match(await text(browser, ".on-board p"), /^Gets first\. Its code goes into nodes\/by_week\.sql\.$/);
    await browser.key("Enter");
    await until(browser, is(card("by_week")));
    assert.equal(await browser.js(is(".on-board")), null);
    assert.equal(await codeOf(served.address, "by_week"), "SELECT * FROM first\n");
    // Its first connection point is where the wire was let go, on the grid. The card before it
    // can be a square wider by now, because it can be the heaviest one since then.
    const at = await browser.js<At>(`(({ x, y }) => ({ x, y }))(${is(card("by_week"))}.getBoundingClientRect())`);
    const zoom = await browser.js<number>(`new DOMMatrix(getComputedStyle(${is(".world")}).transform).a`);
    assert(Math.abs(at.x - place.x) <= 31 * zoom && Math.abs(at.y + 60 * zoom - place.y) <= 11 * zoom, JSON.stringify({ at, place, zoom }));
    // One can go on with its code.
    assert.equal(await text(browser, ".step h2"), "by_week");
    await until(browser, `${is(tab("Code"))}.ariaSelected === "true" && ${is(".editor")}`);
  });

  test(`${name}: a name that is there is refused in the menu, and Escape closes it`, async () => {
    await press("+ Step");
    await until(browser, `document.activeElement?.matches(".on-board input")`);
    await type(browser, "first");
    await browser.key("Enter");
    await until(browser, is(".on-board [role=alert]"));
    assert.equal(await text(browser, ".on-board [role=alert]"), "There is a step `first` already.");
    await browser.key("Escape");
    await until(browser, `!${is(".on-board")}`);
  });

  test(`${name}: a wire connects two cards, but never in a circle`, async () => {
    const to = await middleOf(card("told"));
    await drag(await outOf("second"), to);
    const closed = `[...document.querySelectorAll("[data-closed]")].map((card) => card.dataset.card).sort().join()`;
    assert.equal(await browser.js(closed), "first,numbers");
    assert.equal(await browser.js(`${is("[data-target]")}.dataset.card`), "told");
    await browser.mouse("up", to.x, to.y);
    await until(browser, wire("second", "told"));
    const now = await linesOf(served.address, "told");
    assert.match(now, /run = \["bash", "told.sh", "\{days\}", "\{second\}"\]/);
    assert.match(now, /inputs = \["second"\]/);

    const before = await linesOf(served.address, "first");
    await pull(await outOf("second"), await middleOf(card("first")));
    await nap(300);
    assert.equal(await linesOf(served.address, "first"), before);
    assert.equal(await browser.js(is(".on-board")), null);
    // Taking hold and letting go at once is only a click.
    const point = await outOf("second");
    await pull(point, point);
    await until(browser, `${is(".step h2")}.textContent === "second"`);
  });

  test(`${name}: a click on a wire and Delete take it away`, async () => {
    /** Where the arrow is. */
    const middle = (from: string, to: string) =>
      browser.js<At>(`(() => {
        const out = ${is(card(from))}.getBoundingClientRect(), to = ${is(card(to))}.getBoundingClientRect();
        const ways = [...document.querySelectorAll(".wires path")].map((path) => {
          const at = (far) => { const { x, y } = path.getPointAtLength(far).matrixTransform(path.getScreenCTM()); return { x, y }; };
          const curve = path.getAttribute("d").split("M")[1];
          const [x, y] = curve.trim().split(/[ C]/).map(Number);
          const ends = curve.trim().split(" ").slice(-2).map(Number);
          const matrix = path.getScreenCTM();
          const start = new DOMPoint(x, y).matrixTransform(matrix), end = new DOMPoint(...ends).matrixTransform(matrix);
          return { start, end };
        });
        const near = (a, b) => Math.abs(a - b) < 2;
        const one = ways.find(({ start, end }) => near(start.x, out.right) && near(end.x, to.left)
          && start.y > out.top && start.y < out.bottom && end.y > to.top && end.y < to.bottom);
        return { x: (one.start.x + one.end.x) / 2, y: (one.start.y + one.end.y) / 2 };
      })()`);
    const pick = async (from: string, to: string) => {
      const { x, y } = await middle(from, to);
      await browser.mouse("move", x, y);
      await until(browser, `${is(".glass")}.dataset.over === "wire"`);
      await browser.mouse("down", x, y);
      await browser.mouse("up", x, y);
      await until(browser, is(".wires path[data-picked]"));
      await until(browser, is(".cut-wire"));
    };
    // Its button stays in sight, also when the middle of the wire is not.
    await pick("second", "told");
    await browser.js(`(${is(".canvas")}.focus(), 1)`);
    const isInside = `(() => {
      const [button, board, strip] = [".cut-wire", ".glass", ".corner"].map((one) => document.querySelector(one).getBoundingClientRect());
      return button.top > board.top && button.bottom < strip.top && button.left > board.left && button.right < board.right;
    })()`;
    assert.equal(await browser.js(isInside), true);
    for (const way of ["ArrowUp", "ArrowDown", "ArrowDown", "ArrowLeft", "ArrowRight", "ArrowRight"]) {
      for (let i = 0; i < 12; i += 1) await browser.key(way);
      await until(browser, isInside, `inside after ${way}`);
    }
    // Taken back, the lines are as they were, with every space.
    const whole = await linesOf(served.address, "told");
    await click(browser, ".cut-wire");
    await until(browser, `!(${wire("second", "told")})`);
    await until(browser, `${toast}?.textContent === "Removed the wire from second to told.Undo"`);
    await click(browser, UNDO);
    await until(browser, wire("second", "told"));
    await until(browser, `${toast}?.textContent === "The wire from second to told is back."`);
    assert.equal(await linesOf(served.address, "told"), whole);
    await browser.js(`(${is(".canvas")}.focus(), 1)`);
    await browser.key("f");
    await nap(300);
    await pick("second", "told");
    await click(browser, ".cut-wire");
    await until(browser, `!(${wire("second", "told")})`);
    assert.doesNotMatch(await linesOf(served.address, "told"), /second|inputs/);

    // Its code would not work any more, so the reason is said, and the wire stays.
    await browser.js(`(${is(".canvas")}.focus(), 1)`);
    await browser.key("f");
    await nap(300);
    await pick("first", "second");
    await browser.key("Delete");
    await until(browser, `[...document.querySelectorAll(".part-toast")].some((one) => one.textContent.includes("second.sql still reads"))`);
    assert.match(await linesOf(served.address, "second"), /inputs = \["first"\]/);
  });

  test(`${name}: a wire from a choice asks for which answer`, async () => {
    await pull(await outOf("many"), await middleOf(card("told")));
    await until(browser, is(".on-board .part-one-of"));
    await browser.key("ArrowRight");
    await click(browser, ".on-board [data-kind=main]");
    await until(browser, `!${is(".on-board")}`);
    assert.match(await lines("told", (text) => text.includes("after")), /after = \["many\.no"\]/);
    await click(browser, card("told"));
    await click(browser, tab("Setup"));
    await until(browser, is(`[aria-label="Do not wait for many"]`));
    await browser.js(`${is(`[aria-label="Do not wait for many"]`)}.click()`);
    assert.doesNotMatch(await lines("told", (text) => !text.includes("after")), /many/);
  });

  test(`${name}: the Setup tab changes what a step gets, gives and may do`, async () => {
    await click(browser, card("told"));
    await click(browser, tab("Setup"));
    await until(browser, is(`input[aria-label="Value of days"]`));
    await replace("Value of days", "14");
    await lines("told", (text) => text.includes("days = 14"));
    await until(browser, `${is(".step [role=status]")}?.textContent === "Saved"`);

    // Going away right after Enter does not send it once more, when the old name is gone.
    await replace("Name of the setting", "span");
    await browser.js(`document.activeElement.blur()`);
    await lines("told", (text) => text.includes("span = 14") && text.includes("{span}"));
    await until(browser, is(`input[aria-label="Value of span"]`));
    await nap(300);
    assert.equal(await browser.js(is(".setup [role=alert]")), null);

    await choose("Add an input", "second");
    await until(browser, is(`input[aria-label="Name of the input"]`));
    await replace("Name of the input", "rows");
    await lines("told", (text) => text.includes(`inputs = { rows = "second" }`) && text.includes("{rows}"));
    await until(browser, `${is(`[role="combobox"][aria-label="Where rows comes from"]`)}`);
    await choose("Where rows comes from", "first");
    await lines("told", (text) => text.includes(`rows = "first"`));

    await choose("What output is", "table (csv)");
    await lines("told", (text) => text.includes(`gives = "csv"`));
    await browser.js(`${is(`.setup input[type="checkbox"]`)}.click()`);
    await lines("told", (text) => text.includes(`allow = ["network"]`));
    // Somebody takes it back elsewhere, and the box says so.
    if (served.change) {
      const box = `${is(`.setup input[type="checkbox"]`)}.checked`;
      await nap(1500);
      assert.equal(await browser.js(box), true);
      const file = readFileSync(join(served.folder!, "cakrawala.toml"), "utf8");
      served.change("cakrawala.toml", () => file.replace(/allow = .*\n/, ""));
      await until(browser, `!${box}`);
    }

    // A name that is not possible: the reason, and nothing else is different.
    const before = await linesOf(served.address, "told");
    await replace("Name of the setting", "no good");
    await until(browser, is(".setup [role=alert]"));
    assert.match(await text(browser, ".setup [role=alert]"), /^Not changed\. .*letters/);
    assert.equal(await linesOf(served.address, "told"), before);
    await browser.key("Escape");

    await press("Show in cakrawala.toml");
    await until(browser, `${is(".setup .lines pre")}?.textContent.startsWith("[nodes.told]")`);
  });

  test(`${name}: a step gets another name, or goes`, async () => {
    await click(browser, card("by_week"));
    await click(browser, tab("Setup"));
    await press("Rename");
    await until(browser, `document.activeElement?.ariaLabel === "New name"`);
    await type(browser, "weekly");
    await browser.key("Enter");
    await until(browser, is(card("weekly")));
    assert.equal(await text(browser, ".step h2"), "weekly");
    // Its file does not move, and that is said.
    await until(browser, `[...document.querySelectorAll(".part-toast")].some((one) => one.textContent === "Renamed. Its code is still in nodes/by_week.sql.")`);
    assert.equal(await browser.js(`${is(tab("Setup"))}.ariaSelected`), "true");
    assert.match(await linesOf(served.address, "weekly"), /code = "nodes\/by_week\.sql"/);

    // Somebody needs this one.
    await click(browser, card("first"));
    await click(browser, tab("Setup"));
    await press("Delete step");
    // Nothing is asked that would be refused.
    await until(browser, is(".setup [data-kind=plain]"));
    assert.match(await text(browser, ".setup"), /still needs? first\. Take it out of the code of/);
    await click(browser, ".setup [data-kind=plain]");
    await until(browser, `${is(tab("Code"))}.ariaSelected === "true" && ${is(".step h2")}.textContent !== "first"`);

    await click(browser, card("weekly"));
    await click(browser, tab("Setup"));
    await press("Delete step");
    await until(browser, is(".setup [data-kind=main]"));
    const places = () =>
      browser.js<[string, number, number][]>(`[...document.querySelectorAll("[data-card]")].map((card) => {
        const { x, y } = card.getBoundingClientRect();
        return [card.dataset.card, x, y];
      })`);
    const before = await places();
    await click(browser, ".setup [data-kind=main]");
    await until(browser, `!${is(card("weekly"))}`);
    await nap(400);
    const now = await places();
    // The others close up, but most of them do not move in the window.
    const still = now.filter(([name, x, y]) => before.some((old) => old[0] === name && Math.hypot(old[1] - x, old[2] - y) < 1));
    assert(still.length > now.length / 2, JSON.stringify({ before, now }));
  });

  test(`${name}: a deleted step comes back with one press, if nothing else changed`, async () => {
    const remove = async () => {
      await click(browser, card("told"));
      await click(browser, tab("Setup"));
      await press("Delete step");
      await until(browser, is(".setup [data-kind=main]"));
      await click(browser, ".setup [data-kind=main]");
      await until(browser, `!${is(card("told"))}`);
      await until(browser, `${toast}?.textContent === "Deleted the step told.Undo"`);
    };
    const whole = await linesOf(served.address, "told");
    await remove();
    // Whoever is on it has all the time that they need.
    await browser.js(`(${is(UNDO)}.focus(), 1)`);
    await nap(8500);
    assert.equal(await browser.js(`${is(UNDO)} !== null`), true);
    await browser.key("Enter");
    await until(browser, is(card("told")));
    await until(browser, `${toast}?.textContent === "told is back."`);
    assert.equal(await linesOf(served.address, "told"), whole);
    await until(browser, `${is(".step h2")}.textContent === "told"`);

    // If it did not work, one can try it again.
    await remove();
    await browser.js(`(() => {
      const real = window.fetch;
      window.fetch = (...all) => {
        if (!String(all[0]).endsWith("/undo")) return real(...all);
        window.fetch = real;
        return Promise.reject(new Error("the disk is full"));
      };
      return 1;
    })()`);
    await click(browser, UNDO);
    await until(browser, `${toast}?.textContent === "The disk is full.Undo"`);
    assert.equal(await browser.js(is(card("told"))), null);
    await click(browser, UNDO);
    await until(browser, is(card("told")));
    assert.equal(await linesOf(served.address, "told"), whole);

    // The cross takes only the message away.
    await remove();
    await click(browser, ".part-toast [data-kind=sign]");
    await until(browser, `!${toast}`);
    assert.equal(await browser.js(is(card("told"))), null);
  });

  test(`${name}: the way back stays 8 seconds, and brings nothing back over other changes`, async () => {
    await click(browser, card("many"));
    await click(browser, tab("Setup"));
    await press("Delete step");
    await until(browser, is(".setup [data-kind=main]"));
    await click(browser, ".setup [data-kind=main]");
    await until(browser, is(UNDO));
    await changeSteps(served.address, { do: "add_step", name: "later", kind: "sql", from: null });
    await until(browser, is(card("later")));
    await click(browser, UNDO);
    await until(browser, `${toast}?.textContent === "Nothing was brought back: cakrawala.toml changed after that."`);
    assert.equal(await browser.js(is(card("many"))), null);

    await still(browser);
    // The new card can be outside of what shows.
    await browser.js(`(${is(".canvas")}.focus(), 1)`);
    await browser.key("f");
    await still(browser);
    await click(browser, card("later"));
    await click(browser, tab("Setup"));
    await press("Delete step");
    await until(browser, is(".setup [data-kind=main]"));
    await click(browser, ".setup [data-kind=main]");
    await until(browser, is(UNDO));
    const from = Date.now();
    await browser.mouse("move", 5, 5);
    await nap(6500);
    assert.equal(await browser.js(`${is(UNDO)} !== null`), true, "gone too early");
    await until(browser, `!${toast}`);
    assert(Date.now() - from < 11_000, `it stayed ${Date.now() - from} ms`);
  });

  test(`${name}: data of the project is offered, with a name for it`, async () => {
    await press("+ Data");
    await until(browser, `document.querySelectorAll(".on-board option").length === 2`);
    const files = `[...document.querySelectorAll(".on-board option")].map((one) => one.value)`;
    assert.deepEqual(await browser.js(files), ["numbers.csv", "more/Sales 2026.csv"]);
    await until(browser, `document.activeElement?.matches(".on-board input")`);
    await type(browser, "more/Sales 2026.csv");
    await until(browser, `document.querySelectorAll(".on-board input")[1].value === "sales_2026"`);
    await browser.key("Escape");
    // The first Escape can belong to the list of the browser.
    if (await browser.js(is(".on-board"))) await click(browser, ".on-board [data-kind=main]");
    else {
      await press("+ Data");
      await until(browser, `document.activeElement?.matches(".on-board input")`);
      await type(browser, "more/Sales 2026.csv");
      await click(browser, ".on-board [data-kind=main]");
    }
    await until(browser, is(card("sales_2026")));
    assert.match(await linesOf(served.address, "sales_2026"), /data = "more\/Sales 2026\.csv"/);
  });
}
