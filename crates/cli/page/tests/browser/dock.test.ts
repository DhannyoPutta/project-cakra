// The panel next to the cards: its size, its side, and whether it is there at all.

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

const side = `document.querySelector(".room").dataset.side`;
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

  test(`${name}: the edge of the panel can be dragged and moved with the keyboard`, async () => {
    await putBack(served.address);
    await open(browser);
    const { height } = await boxOf(browser, ".dock");
    const cards = await boxOf(browser, ".canvas");
    await drag(browser, ".edge", (x, y) => [x, y - 90]);
    await until(browser, `Math.abs(document.querySelector(".dock").offsetHeight - ${height + 90}) < 2`);
    assert(Math.abs((await boxOf(browser, ".canvas")).height - (cards.height - 90)) < 2);
    await browser.js(`(document.querySelector(".edge").focus(), 1)`);
    await browser.key("ArrowDown");
    await until(browser, `Math.abs(document.querySelector(".dock").offsetHeight - ${height + 70}) < 2`);
    // The cards keep some room, and so does the panel.
    await drag(browser, ".edge", (x) => [x, 5]);
    assert((await boxOf(browser, ".canvas")).height >= 159);
    assert.equal(await browser.js(over), 0);
    await drag(browser, ".edge", (x) => [x, 895]);
    assert((await boxOf(browser, ".dock")).height >= 110);
    // The usual size again.
    const { x, y } = await boxOf(browser, ".edge i");
    await browser.js(`(document.querySelector(".edge").dispatchEvent(
      new MouseEvent("dblclick", { bubbles: true, clientX: ${x}, clientY: ${y} })), 1)`);
    await until(browser, `document.querySelector(".dock").offsetHeight === 280`);
  });

  test(`${name}: the panel moves to the right by its row or its button, and Escape takes it back`, async () => {
    await putBack(served.address);
    await open(browser);
    await browser.js(`(window.card = document.querySelector(".body"), 1)`);
    await drag(browser, ".step header", () => [1400, 300], async () => {
      await until(browser, `document.querySelector(".target")?.textContent === "Right side"`);
      await browser.key("Escape");
      await until(browser, `document.querySelector(".target") === null`);
    });
    assert.equal(await browser.js(side), "bottom");
    // A small movement is only a click.
    await drag(browser, ".step header", (x, y) => [x + 3, y + 3]);
    assert.equal(await browser.js(side), "bottom");
    await drag(browser, ".step header", () => [1400, 300]);
    await until(browser, `${side} === "right"`);
    const [cards, panel] = [await boxOf(browser, ".canvas"), await boxOf(browser, ".dock")];
    assert(panel.x > cards.x + cards.width && panel.width === 420, JSON.stringify([cards, panel]));
    assert.equal(await browser.js(over), 0);
    // It is still the same panel, so nothing in it was read again.
    assert.equal(await browser.js(`window.card === document.querySelector(".body")`), true);
    await drag(browser, ".edge", (x, y) => [x - 80, y]);
    await until(browser, `Math.abs(document.querySelector(".dock").offsetWidth - 500) < 2`);
    await nap(KEPT);
    await open(browser);
    assert.equal(await browser.js(side), "right", "it is there again the next time");
    assert(Math.abs((await boxOf(browser, ".dock")).width - 500) < 2);
    await click(browser, `[aria-label="Move to the bottom"]`);
    await until(browser, `${side} === "bottom"`);
    assert.equal((await boxOf(browser, ".dock")).height, 280);
    await nap(KEPT);
  });

  test(`${name}: the panel can be hidden and comes back`, async () => {
    await putBack(served.address);
    await open(browser);
    const before = await boxOf(browser, ".canvas");
    await browser.js(`(document.querySelector(${JSON.stringify(tab("Code"))}).focus(), 1)`);
    await browser.key("p");
    await until(browser, isHidden);
    // The focus was on something that is gone.
    assert.equal(await browser.js("document.activeElement.getAttribute('aria-label')"), "Show (P)");
    assert((await boxOf(browser, ".canvas")).height > before.height + 200);
    assert((await boxOf(browser, ".dock")).height < 45);
    assert.equal(await browser.js(over), 0);
    // Another card is named, and the panel stays hidden.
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

  test(`${name}: a question shows although the panel is hidden`, async () => {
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
