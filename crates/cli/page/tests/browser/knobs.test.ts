// Values that somebody changes on a card or in the Setup tab, without touching the code.

import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { browsers, nap, type Browser } from "./browser.ts";
import { chooseWords, still, text, until } from "./hands.ts";
import { allow, codeOf, HOSTILE, linesOf, putBack, serveProject, type Served } from "./project.ts";

const card = (name: string) => `[data-card="${name}"]`;
const above = (name: string) => `.above [data-knobs="${name}"]`;
const is = (selector: string) => `document.querySelector(${JSON.stringify(selector)})`;
const field = (step: string, name: string) => `${above(step)} [aria-label="Value of ${name}"]`;

for (const { name, start } of browsers) {
  let browser: Browser;
  let served: Served;
  before(async () => {
    served = await serveProject("KNOBS");
    browser = await start();
    await putBack(served.address);
    await browser.open("about:blank", 1500, 1100);
    await browser.open(served.address, 1500, 1100);
    await until(browser, is(card("forecast")));
    await browser.js(`[...document.querySelectorAll(".corner button")].find((one) => one.textContent === "100%").click()`);
    await still(browser);
  });
  after(async () => {
    await browser.close();
    served.close();
  });

  const lines = async (step: string, isSo: (text: string) => boolean) => {
    for (let tries = 0; ; tries += 1) {
      const now = await linesOf(served.address, step);
      if (isSo(now)) return now;
      assert(tries < 100, now);
      await nap(50);
    }
  };
  const click = async (browser: Browser, where: string) => {
    const { x, y } = await browser.js<{ x: number; y: number }>(
      `(({ x, y, width, height }) => ({ x: x + width / 2, y: y + height / 2 }))(${is(where)}.getBoundingClientRect())`,
    );
    await browser.mouse("move", x, y);
    await browser.mouse("down", x, y);
    await browser.mouse("up", x, y);
  };
  const isOpen = (step: string) => browser.js<boolean>(`${is(`${card(step)} .knobs`)} !== null`);
  const words = (step: string) => text(browser, `${card(step)} .fold`);
  /** The pointer goes to the head of a card, which brings its real fields. */
  const goTo = async (step: string) => {
    await browser.js(`${is(card(step))}.focus()`);
    if (!(await isOpen(step))) await browser.key("s");
    await still(browser);
    const { x, y } = await browser.js<{ x: number; y: number }>(
      `(({ x, y }) => ({ x: x + 20, y: y + 15 }))(${is(card(step))}.getBoundingClientRect())`,
    );
    await browser.mouse("move", x - 1, y);
    await browser.mouse("move", x, y);
    await until(browser, is(above(step)));
  };
  const type = async (words: string) => {
    for (const letter of words) await browser.key(letter);
  };

  test(`${name}: cards are folded, a click opens one, and those below make room`, async () => {
    const tops = () => browser.js<Record<string, number>>(
      `Object.fromEntries([...document.querySelectorAll("[data-card]")].map((one) => [one.dataset.card, one.offsetTop]))`,
    );
    const top = () => browser.js<number>(`${is(`${card("forecast")} .fold`)}.getBoundingClientRect().y`);
    assert.equal(await browser.js(`document.querySelectorAll(".card .knobs").length`), 0);
    assert.equal(await words("forecast"), "6 settings");
    assert.equal(await browser.js(`${is(`${card("last")} .fold`)}`), null);
    // All of the card has to be in the window, or the board moves to show it.
    await browser.js(`${is(card("forecast"))}.focus()`);
    await still(browser);
    const [before, line] = [await tops(), await top()];
    const chosen = `document.querySelector('[data-card][aria-pressed="true"]')?.dataset.card`;
    const wasChosen = await browser.js(chosen);

    await click(browser, `${card("forecast")} .fold`);
    await until(browser, is(`${card("forecast")} .knobs`));
    assert.equal(await browser.js(chosen), wasChosen);
    await still(browser);
    const now = await tops();
    assert.equal(now.forecast, before.forecast);
    assert(Object.entries(now).every(([name, top]) => top >= before[name]!));
    assert(Object.entries(now).some(([name, top]) => top > before[name]!), JSON.stringify([before, now]));
    assert(Math.abs((await top()) - line) < 1);

    // It is so again after a new load, and in no file of the project.
    await browser.open("about:blank", 1500, 1100);
    await browser.open(served.address, 1500, 1100);
    await until(browser, is(`${card("forecast")} .knobs`));
    assert.equal(await isOpen("many"), false);
    await still(browser);
    await browser.js(`[...document.querySelectorAll(".corner button")].find((one) => one.textContent === "100%").click()`);
    await browser.js(`${is(card("forecast"))}.focus()`);
    await still(browser);

    await click(browser, `${card("forecast")} .fold`);
    await until(browser, `!${is(`${card("forecast")} .knobs`)}`);
    assert.deepEqual(await tops(), before);
    // Without a mouse.
    await browser.js(`${is(card("forecast"))}.focus()`);
    await browser.key("s");
    await until(browser, is(`${card("forecast")} .knobs`));
    assert.equal(await text(browser, ".canvas > .unseen[role=status]"), "The settings of forecast are open.");
    // Two quick clicks do the same as one, and change nothing that is where the line was.
    const values = await lines("forecast", () => true);
    const at = await browser.js<{ x: number; y: number }>(
      `(({ x, y }) => ({ x: x + 60, y: y + 15 }))(${is(`${card("forecast")} .fold`)}.getBoundingClientRect())`,
    );
    await browser.mouse("move", at.x, at.y);
    for (const what of ["down", "up", "down", "up"] as const) await browser.mouse(what, at.x, at.y);
    await nap(500);
    assert.equal(await isOpen("forecast"), false);
    assert.equal(await lines("forecast", () => true), values);
    await click(browser, `${card("forecast")} .fold`);
    await until(browser, is(`${card("forecast")} .knobs`));
    // A drag by that line moves the card and opens nothing.
    const { x, y } = await browser.js<{ x: number; y: number }>(
      `(({ x, y }) => ({ x: x + 60, y: y + 15 }))(${is(`${card("forecast")} .fold`)}.getBoundingClientRect())`,
    );
    await browser.mouse("move", x, y);
    await browser.mouse("down", x, y);
    await browser.mouse("move", x + 30, y + 30);
    await browser.key("Escape");
    await browser.mouse("up", x + 30, y + 30);
    assert.equal(await isOpen("forecast"), true);
  });

  test(`${name}: a card shows what its code takes, exactly where the real fields are`, async () => {
    const drawn = await browser.js<string[]>(`[...${is(card("forecast"))}.querySelectorAll(".part-knob")].map((one) => one.textContent)`);
    assert.deepEqual(drawn, ["days7", "averagemean", "round_to0.1", "skip_holidaysoff", `title${HOSTILE.replaceAll(`"`, "'")}`, "citynot set"]);
    assert.equal(await browser.js(`window.isHtml`), undefined);
    await goTo("forecast");
    const boxes = (where: string, what: string) => browser.js<number[][]>(
      `[...${is(where)}.querySelectorAll(${JSON.stringify(what)})].filter((one) => getComputedStyle(one.closest("svg") ?? one).opacity !== "0").map((one) => {
        const { x, y, width, height } = one.getBoundingClientRect();
        return [x, y, width, height];
      })`,
    );
    const rows = await boxes(card("forecast"), ".part-knob, .part-knob-value");
    assert.equal(rows.length, 12);
    // Less than a tenth of a pixel is only how the browser counts.
    const isAt = (now: number[][], then: number[][]) => {
      const far = now.flatMap((box, i) => box.map((length, side) => Math.abs(length - then[i]![side]!)));
      assert(now.length === then.length && Math.max(...far) < 0.1, JSON.stringify({ now, then }));
    };
    isAt(await boxes(above("forecast"), ".part-knob, .part-knob-value"), rows);
    // The card has all of its signs in one drawing.
    const signs = await boxes(card("forecast"), ".knob-signs path:not([data-is=open])");
    assert.equal(signs.length, 5);
    isAt(await boxes(above("forecast"), "svg path"), signs);
  });

  test(`${name}: a card clips only what is too long, and has no drawing for each sign`, async () => {
    // The browser sorts each of these again in every frame, and 200 cards would be slow.
    const [clipped, drawings] = await browser.js<[string[], number]>(`(() => {
      const card = ${is(card("forecast"))};
      return [
        [...card.querySelectorAll(".knobs *")].filter((one) => getComputedStyle(one).overflowX !== "visible" && one.closest("svg") === null).map((one) => one.textContent),
        card.querySelectorAll(".knobs svg").length + card.querySelectorAll("svg.knob-signs").length,
      ];
    })()`);
    assert.deepEqual(clipped, [HOSTILE.replaceAll(`"`, "'")]);
    assert.equal(drawings, 1);
  });

  test(`${name}: arrows, typing, a menu and a box change only the project file`, async () => {
    const code = await codeOf(served.address, "forecast");
    await goTo("forecast");
    const more = `${above("forecast")} [aria-label="More days"]`;
    await click(browser, more);
    await click(browser, more);
    await click(browser, more);
    // It shows at once, also on the card itself.
    assert.equal(await browser.js(`${is(field("forecast", "days"))}.value`), "10");
    assert.equal(await text(browser, `${card("forecast")} .part-knob[data-changed]`), "days10");
    await lines("forecast", (text) => text.includes("settings = { days = 10 }"));

    await click(browser, field("forecast", "round_to"));
    await browser.key("ArrowUp");
    await type("0.25");
    // Away from the card, and what is typed stays.
    const { x, y } = await browser.js<{ x: number; y: number }>(
      `(({ x, y }) => ({ x: x + 6, y: y + 6 }))(${is(".glass")}.getBoundingClientRect())`,
    );
    await browser.mouse("move", x, y);
    await nap(50);
    assert.equal(await browser.js(`${is(field("forecast", "round_to"))}.value`), "0.25");
    await browser.key("Enter");
    await lines("forecast", (text) => text.includes("round_to = 0.25"));

    await goTo("forecast");
    await chooseWords(browser, field("forecast", "average"), "median");
    await click(browser, field("forecast", "skip_holidays"));
    await lines("forecast", (text) => text.includes(`average = "median"`) && text.includes("skip_holidays = true"));
    assert.equal(await codeOf(served.address, "forecast"), code);

    // What the code says anyway does not have to be written.
    await chooseWords(browser, field("forecast", "average"), "mean");
    await click(browser, field("forecast", "skip_holidays"));
    await click(browser, field("forecast", "days"));
    await browser.key("Backspace");
    await browser.key("Enter");
    await lines("forecast", (text) => text.includes("settings = { round_to = 0.25 }"));
    assert.equal(await browser.js(`${is(field("forecast", "days"))}.value`), "7");
  });

  test(`${name}: the wheel over an open list of a card scrolls the list and not the board`, async () => {
    await goTo("many");
    const board = `${is(".world")}.style.transform`;
    const before = await browser.js(board);
    await click(browser, field("many", "city"));
    await until(browser, is(".part-lines"));
    const { x, y } = await browser.js<{ x: number; y: number }>(
      `(({ x, y, width }) => ({ x: x + width / 2, y: y + 40 }))(${is(".part-lines")}.getBoundingClientRect())`,
    );
    const top = `${is(".part-lines")}?.scrollTop`;
    const end = `${is(".part-lines")}.scrollTop + ${is(".part-lines")}.clientHeight >= ${is(".part-lines")}.scrollHeight - 1`;
    // What just opened needs a moment before it hears the wheel.
    for (let tries = 0; !(await browser.js(`${top} > 0`)); tries += 1) {
      assert(tries < 20, "the list stays where it is");
      await browser.wheel(x, y, { y: 120 });
      await nap(100);
      assert.equal(await browser.js(board), before);
    }
    // Also where the list ends.
    for (let tries = 0; !(await browser.js(end)); tries += 1) {
      assert(tries < 100);
      await browser.wheel(x, y, { y: 600 });
      await nap(50);
    }
    await browser.wheel(x, y, { y: 600 });
    await nap(200);
    assert.equal(await browser.js(end), true);
    assert.equal(await browser.js(board), before);
    await browser.key("Escape");
    // The board is there again.
    const own = await browser.js<{ x: number; y: number }>(`(({ x, y }) => ({ x: x + 5, y: y + 5 }))(${is(field("many", "city"))}.getBoundingClientRect())`);
    await browser.wheel(own.x, own.y, { y: 120 });
    await until(browser, `${board} !== ${JSON.stringify(before)}`);
    await browser.js(`[...document.querySelectorAll(".corner button")].find((one) => one.textContent === "100%").click()`);
  });

  test(`${name}: what does not fit is refused and goes away again`, async () => {
    await goTo("forecast");
    await click(browser, field("forecast", "days"));
    await type("soon");
    await browser.key("Enter");
    await until(browser, `[...document.querySelectorAll(".part-toast")].some((one) => one.textContent.includes("days is a whole number, such as 7"))`);
    assert.equal(await browser.js(`${is(field("forecast", "days"))}.value`), "7");
    assert.doesNotMatch(await linesOf(served.address, "forecast"), /days/);
    await type("9");
    await browser.key("Escape");
    assert.equal(await browser.js(`${is(field("forecast", "days"))}.value`), "7");
  });

  test(`${name}: a refused value goes back to the last one that was saved`, async () => {
    await goTo("forecast");
    const more = `${above("forecast")} [aria-label="More days"]`;
    const days = () => browser.js(`${is(field("forecast", "days"))}.value`);
    // From here on, the news about the project can be held back.
    await browser.js(`(() => {
      const { prototype } = ReadableStreamDefaultReader;
      const read = prototype.read;
      window.asked = 0;
      prototype.read = async function () {
        window.asked += 1;
        const news = await read.call(this);
        while (window.isHeld) await new Promise((then) => setTimeout(then, 20));
        return news;
      };
      return 1;
    })()`);
    await click(browser, more);
    await lines("forecast", (text) => text.includes("days = 8"));
    // The news of that one was asked for before.
    await until(browser, "window.asked > 0");
    await browser.js("window.isHeld = true");
    await click(browser, more);
    await lines("forecast", (text) => text.includes("days = 9"));
    await click(browser, field("forecast", "days"));
    await type("soon");
    await browser.key("Enter");
    // The answer is a refusal, and the field gives up what was typed.
    await until(browser, `${is(field("forecast", "days"))}.value !== "soon"`);
    assert.equal(await days(), "9");
    await browser.js("window.isHeld = false");
    await nap(500);
    assert.equal(await days(), "9");
    const less = `${above("forecast")} [aria-label="Less days"]`;
    await click(browser, less);
    await click(browser, less);
    await lines("forecast", (text) => !text.includes("days"));
    assert.equal(await days(), "7");
  });

  test(`${name}: nothing runs with the old value if the new one was refused`, async () => {
    await allow(served.address);
    // The page hears of the yes a moment later.
    await nap(1500);
    await goTo("forecast");
    await click(browser, field("forecast", "days"));
    await type("7.5");
    // The click takes the focus out of the field, which sends it.
    await click(browser, ".top [data-kind=main]");
    await until(browser, `${is(".ask")}?.textContent.startsWith("A change was refused, so nothing ran.")`);
    assert.match(await text(browser, ".ask"), /`days` is a whole number, such as 7/);
    assert.doesNotMatch(await text(browser, ".top"), /Running|failed/);
    // A box that just came takes no clicks yet.
    await nap(1000);
    await click(browser, ".ask button");
    await until(browser, `!${is(".ask")}`);
  });

  test(`${name}: what only the code knows is not set again when its field is empty`, async () => {
    await goTo("forecast");
    await click(browser, field("forecast", "city"));
    await type("Solo");
    await browser.key("Enter");
    await lines("forecast", (text) => text.includes(`city = "Solo"`));
    await browser.key("Backspace");
    await browser.key("Enter");
    await lines("forecast", (text) => !text.includes("city"));
  });

  test(`${name}: the options of a script are changed in its command line`, async () => {
    await goTo("report");
    await click(browser, `${above("report")} [aria-label="More --days"]`);
    await click(browser, field("report", "--quiet"));
    const now = await lines("report", (text) => text.includes("--quiet") && text.includes(`"8"`));
    assert.match(now, /run = \["python", "report.py", "\{numbers\}", "--days", "8", "--quiet"\]/);
  });

  test(`${name}: a card with many shows ten, and the Setup tab all of them`, async () => {
    await goTo("many");
    assert.equal(await browser.js(`${is(above("many"))}.querySelectorAll(".part-knob").length`), 10);
    await click(browser, `${above("many")} .more`);
    await until(browser, is(`.setup [aria-label="Value of n13"]`));
    await click(browser, `.setup [aria-label="More n13"]`);
    await click(browser, `.setup [aria-label="More n1"]`);
    await lines("many", (text) => text.includes("n13 = 14") && text.includes("n1 = 2"));
    await browser.js(`[...document.querySelectorAll(".setup [data-kind=text]")].find((one) => one.textContent.startsWith("Put all back")).click()`);
    await lines("many", (text) => !text.includes("settings"));
    await until(browser, `![...document.querySelectorAll(".setup [data-kind=text]")].some((one) => one.textContent.startsWith("Put all back"))`);
  });

  test(`${name}: a card is still dragged by its values, and they go along`, async () => {
    await goTo("forecast");
    const top = () => browser.js<number>(`${is(card("forecast"))}.offsetTop`);
    const before = await top();
    const { x, y } = await browser.js<{ x: number; y: number }>(
      `(({ x, y }) => ({ x, y }))(${is(`${card("forecast")} .part-knob-name`)}.getBoundingClientRect())`,
    );
    await browser.mouse("move", x + 5, y + 5);
    await browser.mouse("down", x + 5, y + 5);
    await browser.mouse("move", x + 5, y - 30);
    await browser.mouse("move", x + 5, y - 75);
    await until(browser, `!${is(above("forecast"))}`);
    await browser.mouse("up", x + 5, y - 75);
    await still(browser);
    assert.notEqual(await top(), before);
    await goTo("forecast");
    const [real, drawn] = await browser.js<[number, number]>(
      `[${is(`${above("forecast")} .part-knob`)}, ${is(`${card("forecast")} .part-knob`)}].map((one) => Math.round(one.getBoundingClientRect().y))`,
    );
    assert.equal(real, drawn);
  });

  test(`${name}: keys in a field are not for the board`, async () => {
    await goTo("forecast");
    const before = await browser.js(`${is(".world")}.style.transform`);
    await click(browser, field("forecast", "title"));
    await type("f0+");
    await browser.key("ArrowLeft");
    assert.equal(await browser.js(`${is(".world")}.style.transform`), before);
    await browser.key("Escape");
  });

}
