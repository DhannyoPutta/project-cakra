// The areas next to the cards: how large they are, which tabs stand where, and whether they are
// there at all.

import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { browsers, nap, type Browser } from "./browser.ts";
import { click, tab, text, until } from "./hands.ts";
import { putBack, serveProject, type Served } from "./project.ts";

let served: Served;
before(async () => {
  served = await serveProject("SMALL");
});
after(() => served?.close());

type Box = { x: number; y: number; width: number; height: number };
const boxOf = (browser: Browser, where: string) =>
  browser.js<Box>(`(({ x, y, width, height }) => ({ x, y, width, height }))(
    document.querySelector(${JSON.stringify(where)}).getBoundingClientRect())`);

const open = async (browser: Browser) => {
  await browser.open("about:blank", 1440, 900);
  await browser.open(served.address, 1440, 900);
  await until(browser, `document.querySelectorAll("[data-card]").length === 5`);
};

/** From the middle of something. `end` happens before it is let go. */
const drag = async (browser: Browser, where: string, to: (x: number, y: number) => [number, number], end = async () => {}) => {
  const box = await boxOf(browser, where);
  const [x, y] = [box.x + box.width / 2, box.y + box.height / 2];
  const [toX, toY] = to(x, y);
  await browser.mouse("move", x, y);
  await browser.mouse("down", x, y);
  await browser.mouse("move", (x + toX) / 2, (y + toY) / 2);
  await browser.mouse("move", toX, toY);
  await end();
  await browser.mouse("up", toX, toY);
};

/** The tabs of each area, and which one is open. */
const areas = `[...document.querySelectorAll(".area")].map((area) => [...area.querySelectorAll('[role="tab"]')]
  .map((tab) => (tab.ariaSelected === "true" ? "*" : "") + tab.dataset.tab).join(" ")).join(" | ")`;
const ALONE = "*Result Code Setup Output Why Scratchpad Views History Terminal";
/** The size of the area with all tabs. */
const height = `document.querySelector(".area").offsetHeight`;
const isHidden = `document.querySelector(".room").dataset.hidden !== undefined`;
const over = `Math.max(document.documentElement.scrollHeight - innerHeight, document.documentElement.scrollWidth - innerWidth)`;
/** Longer than the page waits before it tells the server. */
const KEPT = 700;

for (const { name, start } of browsers) {
  let browser: Browser;
  before(async () => {
    browser = await start();
  });
  after(() => browser.close());

  test(`${name}: the line below the cards can be dragged and moved with the keyboard`, async () => {
    await putBack(served.address);
    await open(browser);
    const before = await boxOf(browser, ".area");
    const cards = await boxOf(browser, ".canvas");
    assert(Math.abs(cards.height * 2 - before.height * 3) < 6, "three parts to two");
    // What the next picture shows. The page looks at the size before that, and so before this.
    const card = `Math.round(document.querySelector("[data-card]").getBoundingClientRect().y)`;
    await browser.js(`(new ResizeObserver(() => (window.drawn = ${card})).observe(document.querySelector(".canvas")), 1)`);
    await drag(browser, ".edge", (x, y) => [x, y - 90]);
    await until(browser, `Math.abs(${height} - ${before.height + 90}) < 2`);
    await nap(200);
    assert.equal(await browser.js("window.drawn"), await browser.js(card), "the cards are at their place at once");
    assert(Math.abs((await boxOf(browser, ".canvas")).height - (cards.height - 90)) < 2);
    await browser.js(`(document.querySelector(".edge").focus(), 1)`);
    await browser.key("ArrowDown");
    await until(browser, `Math.abs(${height} - ${before.height + 70}) < 2`);
    // The cards keep some room, and so do the tabs.
    await drag(browser, ".edge", (x) => [x, 5]);
    assert((await boxOf(browser, ".canvas")).height >= 159);
    assert.equal(await browser.js(over), 0);
    await drag(browser, ".edge", (x) => [x, 895]);
    assert((await boxOf(browser, ".area")).height >= 110);
    // The usual size again.
    const { x, y } = await boxOf(browser, ".edge i");
    await browser.js(`(document.querySelector(".edge").dispatchEvent(
      new MouseEvent("dblclick", { bubbles: true, clientX: ${x}, clientY: ${y} })), 1)`);
    await until(browser, `${height} === ${before.height}`);
  });

  test(`${name}: a tab can stand anywhere, and Escape takes it back`, async () => {
    await putBack(served.address);
    await open(browser);
    await click(browser, `[data-card="numbered"]`);
    const zoom = `document.querySelector(".world").style.transform`;
    await browser.js(`(window.canvas = document.querySelector(".canvas"), window.table = document.querySelector(".body"), 1)`);
    const area = await boxOf(browser, ".area");
    const toLeft = (): [number, number] => [area.x + 60, area.y + area.height / 2];
    await drag(browser, tab("Code"), toLeft, async () => {
      await until(browser, `document.querySelector(".target")?.textContent === "On the left"`);
      assert.equal(await text(browser, ".in-hand"), "Code");
      await browser.key("Escape");
      await until(browser, `!document.querySelector(".target, .in-hand")`);
    });
    // A small movement is only a click.
    await drag(browser, tab("Setup"), (x, y) => [x + 3, y + 3]);
    assert.equal(await browser.js(areas), "Result Code *Setup Output Why Scratchpad Views History Terminal");
    await click(browser, tab("Result"));

    await drag(browser, tab("Code"), toLeft);
    await until(browser, `${areas} === "*Code | *Result Setup Output Why Scratchpad Views History Terminal"`);
    assert.equal(await browser.js(over), 0);
    // Nothing else began anew.
    assert.equal(await browser.js(`window.canvas === document.querySelector(".canvas")`), true);
    assert.equal(await browser.js(`window.table === document.querySelectorAll(".body")[1]`), true);
    const row = await boxOf(browser, tab("Code"));
    await drag(browser, tab("Setup"), () => [row.x + 90, row.y + 10]);
    await until(browser, `${areas} === "Code *Setup | *Result Output Why Scratchpad Views History Terminal"`);
    await click(browser, tab("Code"));

    // A drag that was taken back or goes nowhere is no click on the tab either.
    const top = await boxOf(browser, ".top");
    for (const key of ["Escape", null]) {
      await drag(browser, tab("Setup"), (x, y) => [x + 20, y], async () => {
        await until(browser, `document.querySelector(".in-hand")`);
        await browser.mouse("move", top.x + 5, top.y + 5);
        if (key) await browser.key(key);
        const box = await boxOf(browser, tab("Setup"));
        await browser.mouse("move", box.x + 5, box.y + 5);
      });
      await nap(50);
      assert.equal(await browser.js(areas), "*Code Setup | *Result Output Why Scratchpad Views History Terminal", `after ${key}: ${await browser.js(areas)}`);
    }
    // And the next one is one again.
    await click(browser, tab("Setup"));
    assert.equal(await browser.js(areas), "Code *Setup | *Result Output Why Scratchpad Views History Terminal");
    await click(browser, tab("Code"));

    // What was typed and not sent yet comes along, also when another tab of the area leaves.
    await click(browser, tab("Setup"));
    const typed = `[...document.querySelectorAll('.body input')].some((one) => one.value === "half")`;
    await browser.js(`([...document.querySelectorAll(".body button")].find((one) => one.textContent.startsWith("Rename")).click(), 1)`);
    await until(browser, `document.activeElement.matches(".body input")`);
    await browser.js(`(document.activeElement.select(), document.execCommand("insertText", false, "half"), 1)`);
    await until(browser, typed);
    const below = await boxOf(browser, `.area:has([data-tab="Result"])`);
    await drag(browser, tab("Code"), () => [row.x + 200, area.y + area.height - 10]);
    await until(browser, `${areas}.split(" | ").length === 3`);
    assert(await browser.js(typed), "Code left");
    await drag(browser, tab("Setup"), () => [below.x + below.width - 60, below.y + 10]);
    await until(browser, `${areas}.split(" | ").length === 2`);
    assert(await browser.js(typed), "Setup went to the others");
    await click(browser, tab("Result"));
    await drag(browser, tab("Setup"), () => [row.x + 90, row.y + 10]);
    await until(browser, `${areas} === "Code *Setup | *Result Output Why Scratchpad Views History Terminal"`);
    await click(browser, tab("Code"));

    // All of them follow the cards.
    const seen = await browser.js(zoom);
    await click(browser, `[data-card="total"]`);
    await until(browser, `document.querySelector(".cm-content")?.textContent.includes("from numbered")`);
    assert.equal(await browser.js(areas), "*Code Setup | *Result Output Why Scratchpad Views History Terminal");
    assert.deepEqual(await browser.js(`[...document.querySelectorAll(".step h2")].map((name) => name.textContent)`), ["total", "total"]);
    assert.equal(await browser.js(zoom), seen);
    // Data has no code, but its other tabs are there.
    await click(browser, `[data-card="sales"]`);
    await until(browser, `${areas} === "*Setup | *Result Scratchpad Views History Terminal"`);

    await nap(KEPT);
    await open(browser);
    assert.equal(await browser.js(areas), "*Code Setup | *Result Output Why Scratchpad Views History Terminal", "it is there again the next time");
    // The line between the two moves only them.
    const [first] = await browser.js<number[]>(`[...document.querySelectorAll(".area")].map((area) => area.offsetWidth)`);
    await drag(browser, `.edge[aria-orientation="vertical"]`, (x, y) => [x - 80, y]);
    await until(browser, `Math.abs(document.querySelector(".area").offsetWidth - ${first! - 80}) < 2`);

    // The whole row at once, to the right of the cards.
    const board = await boxOf(browser, ".canvas");
    await drag(browser, `.area:has([id$="Why"]) .end`, () => [board.x + board.width - 20, board.y + board.height / 2]);
    await until(browser, `document.querySelector(".canvas").offsetWidth < 900`);
    assert.equal(await browser.js(over), 0);
    await nap(KEPT);
    await putBack(served.address);
  });

  test(`${name}: the areas can be arranged without a mouse`, async () => {
    await putBack(served.address);
    await open(browser);
    await browser.js(`(document.querySelector(${JSON.stringify(tab("Result"))}).focus(), 1)`);
    await browser.key("ArrowRight");
    await until(browser, `document.activeElement.dataset.tab === "Code"`);
    const press = async (words: string) => {
      const found = `[...document.querySelectorAll(".popup button")].find((one) => (one.ariaLabel ?? one.textContent) === ${JSON.stringify(words)})`;
      await browser.js(`(${found}.focus(), 1)`);
      await browser.key("Enter");
      await until(browser, `!document.querySelector(".popup")`);
    };
    const openMenu = async (name: string) => {
      await browser.js(`(document.querySelector('[aria-label="Move ${name}"]').focus(), 1)`);
      await browser.key("Enter");
      await until(browser, `document.activeElement.matches(".popup")`);
    };
    await openMenu("Code");
    // Everything is where it was at first.
    assert(!(await text(browser, ".popup")).includes("Put everything back"));
    await browser.key("Escape");
    await until(browser, `document.activeElement.ariaLabel === "Move Code"`);
    await openMenu("Code");
    await press("On the left");
    await until(browser, `${areas} === "*Code | *Result Setup Output Why Scratchpad Views History Terminal"`);
    assert.equal(await browser.js(`document.activeElement.dataset.tab`), "Code");
    await openMenu("Result");
    await press("Together with Code");
    await until(browser, `${areas} === "*Result Code | *Setup Output Why Scratchpad Views History Terminal"`);
    await openMenu("Setup");
    await press("Put everything back");
    await until(browser, `document.querySelectorAll(".area").length === 1`);
    assert.equal(await browser.js(`document.activeElement.dataset.tab`), "Setup");

    // The button closes it too.
    const more = `.signs [aria-expanded]`;
    for (const there of [true, false, true, false]) {
      await click(browser, more);
      await nap(50);
      assert.equal(await browser.js(`document.querySelector(".popup") !== null`), there);
    }

    // The other button of the mouse opens it for any tab, and a click elsewhere closes it.
    await browser.js(`(document.querySelector(${JSON.stringify(tab("Why"))}).dispatchEvent(
      new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 300, clientY: 880 })), 1)`);
    await until(browser, `document.querySelector(".popup h2")?.textContent === "Move Why"`);
    assert.equal(await browser.js(over), 0, "it stays inside of the window");
    await click(browser, `[data-card="total"]`);
    await until(browser, `!document.querySelector(".popup")`);
    await click(browser, `[aria-label="Move to the right"]`);
    await until(browser, `document.querySelector(".area").offsetLeft > 700`);
    await click(browser, `[aria-label="Move to the bottom"]`);
    await until(browser, `document.querySelector(".area").offsetLeft === 0`);
    assert.equal(await browser.js(areas), ALONE);
    await nap(KEPT);
  });

  test(`${name}: the areas can be hidden and come back`, async () => {
    await putBack(served.address);
    await open(browser);
    const before = await boxOf(browser, ".canvas");
    await browser.js(`(document.querySelector(${JSON.stringify(tab("Code"))}).focus(), 1)`);
    await browser.key("p");
    await until(browser, isHidden);
    // The focus was on something that is gone.
    assert.equal(await browser.js("document.activeElement.getAttribute('aria-label')"), "Show (P)");
    assert((await boxOf(browser, ".canvas")).height > before.height + 200);
    assert((await boxOf(browser, ".area")).height < 45);
    assert.equal(await browser.js(over), 0);
    assert.equal(await browser.js(`document.querySelector(".room").style.minHeight`), "420px");
    // Another card is named, and the areas stay hidden.
    await click(browser, `[data-card="numbered"]`);
    await until(browser, `document.querySelector(".step h2").textContent === "numbered"`);
    assert.equal(await browser.js(isHidden), true);
    await nap(KEPT);
    await open(browser);
    assert.equal(await browser.js(isHidden), true);
    await click(browser, ".step header");
    await until(browser, `!(${isHidden})`);
    await click(browser, `[aria-label="Hide (P)"]`);
    await until(browser, isHidden);
    await click(browser, `[aria-label="Show (P)"]`);
    await until(browser, `!(${isHidden})`);
    await nap(KEPT);
  });

  test(`${name}: a question shows although the areas are hidden`, async () => {
    const board = await serveProject("ASKING");
    try {
      if (!board.change) return;
      await browser.open("about:blank", 1440, 900);
      await browser.open(board.address, 1440, 900);
      await until(browser, `document.querySelectorAll("[data-card]").length === 3`);
      await browser.key("p");
      await until(browser, isHidden);
      await click(browser, ".top .go");
      await until(browser, `document.querySelector(".ask .body")`);
      assert((await boxOf(browser, ".ask")).height > 200);
      // It cannot be hidden, or the run would wait for an answer that nobody sees.
      await browser.key("p");
      assert.equal(await browser.js(`document.querySelector(".ask .body") !== null`), true);
      await browser.key("Escape");
      await until(browser, isHidden);
      assert.equal(await text(browser, ".ask"), "");
    } finally {
      board.close();
    }
  });
}
