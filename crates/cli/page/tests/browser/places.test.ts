// Moving cards, tidying up, and changes from another editor, on the real program.

import assert from "node:assert/strict";
import { existsSync, readFileSync, rmSync } from "node:fs";
import { join } from "node:path";
import { after, before, test } from "node:test";
import { browsers, nap, type Browser } from "./browser.ts";
import { click, text, until } from "./hands.ts";
import { serveProject, type Served } from "./project.ts";

let served: Served;
before(async () => {
  served = await serveProject("SMALL");
});
after(() => served?.close());

type At = { x: number; y: number };
type All = Record<string, At>;

const PLACES = `Object.fromEntries([...document.querySelectorAll("[data-card]")].map((card) =>
  [card.dataset.card, { x: card.offsetLeft, y: card.offsetTop }]))`;
const placesIn = (browser: Browser) => browser.js<All>(PLACES);
const zoomIn = (browser: Browser) =>
  browser.js<number>(`new DOMMatrix(getComputedStyle(document.querySelector(".world")).transform).a`);

async function open(browser: Browser) {
  await browser.open("about:blank", 1440, 900);
  await browser.open(served.address, 1440, 900);
  await until(browser, `document.querySelectorAll("[data-card]").length === 5`);
  await nap(300);
}

/** Drags a card by so many pixels of the window. */
async function drag(browser: Browser, name: string, by: At) {
  const { x, y } = await browser.js<At>(`(({ x, y, width }) => ({ x: x + width / 2, y: y + 12 }))(
    document.querySelector('[data-card="${name}"]').getBoundingClientRect())`);
  await browser.mouse("move", x, y);
  await browser.mouse("down", x, y);
  for (const part of [0.3, 0.7, 1]) await browser.mouse("move", x + part * by.x, y + part * by.y);
  await browser.mouse("up", x + by.x, y + by.y);
  await browser.js("new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(() => done(1))))");
}

const button = (words: string) =>
  `[...document.querySelectorAll(".corner button")].find((one) => one.textContent === "${words}")`;
const press = async (browser: Browser, words: string) => {
  await until(browser, button(words));
  await browser.js(`${button(words)}.click() ?? 1`);
};

for (const { name, start } of browsers) {
  let browser: Browser;
  before(async () => {
    browser = await start();
  });
  after(() => browser.close());

  test(`${name}: a card that was moved is there again, and tidying can be taken back`, async () => {
    await open(browser);
    const home = await placesIn(browser);
    await drag(browser, "total", { x: 60, y: 150 });
    const moved = await placesIn(browser);
    assert(moved.total!.y > home.total!.y + 100);
    assert.deepEqual({ ...moved, total: null }, { ...home, total: null }, "only that card moved");
    // One small file, once the server has it.
    const file = served.folder && join(served.folder, "layout/total.toml");
    for (let tries = 0; file && !existsSync(file); tries += 1) {
      assert(tries < 100, "no file");
      await nap(50);
    }
    const isRight = /^after = "numbered"\nby = \[-?\d+, -?\d+\]\n$/;
    if (file) assert(isRight.test(readFileSync(file, "utf8")), readFileSync(file, "utf8"));

    await nap(500);
    await open(browser);
    assert.deepEqual(await placesIn(browser), moved, "after loading the page again");

    await press(browser, "Tidy up");
    await until(browser, `JSON.stringify(${PLACES}) === ${JSON.stringify(JSON.stringify(home))}`);
    // What the server says comes late, so it still speaks of what was before.
    await browser.js(`(() => {
      const { prototype } = ReadableStreamDefaultReader;
      const read = prototype.read;
      prototype.read = async function () {
        const part = await read.call(this);
        await new Promise((done) => setTimeout(done, 150));
        return part;
      };
      return 1;
    })()`);
    // The page waited for the next message already, so that one is not late.
    await press(browser, "Put back");
    await nap(600);
    await press(browser, "Tidy up");
    await until(browser, button("Put back"));
    const seen = await browser.js<string[]>(`new Promise((done) => {
      const [seen, until] = [[], performance.now() + 1500];
      ${button("Put back")}.click();
      requestAnimationFrame(function look() {
        const now = JSON.stringify(${PLACES});
        if (now !== seen.at(-1)) seen.push(now);
        if (performance.now() < until) requestAnimationFrame(look);
        else done(seen);
      });
    })`);
    // The first picture can still be the one before the click.
    assert.equal(seen.at(-1), JSON.stringify(moved));
    assert(seen.length <= 2, `it jumped: ${seen.join("\n")}`);
    await press(browser, "Tidy up");
    await until(browser, button("Put back"));
    await press(browser, "Put back");
    await until(browser, `JSON.stringify(${PLACES}) === ${JSON.stringify(JSON.stringify(moved))}`);
    await press(browser, "Tidy up");
    await until(browser, button("Put back"));
    await nap(500);
    await open(browser);
    assert.deepEqual(await placesIn(browser), home);
    if (file) assert(!existsSync(file));
  });

  test(`${name}: without snapping, a card stays exactly where it was dropped`, async () => {
    await open(browser);
    const home = await placesIn(browser);
    await press(browser, "Snap: on");
    await until(browser, button("Snap: off"));
    await drag(browser, "total", { x: 33, y: 97 });
    const zoom = await zoomIn(browser);
    const free = (await placesIn(browser)).total!;
    assert(Math.abs(free.x - home.total!.x - 33 / zoom) <= 1.5, JSON.stringify([free, home.total, zoom]));
    assert(Math.abs(free.y - home.total!.y - 97 / zoom) <= 1.5);
    await nap(500);
    await open(browser);
    // A card between the lines says that snapping is off.
    await until(browser, button("Snap: off"));
    const again = (await placesIn(browser)).total!;
    assert(Math.hypot(again.x - free.x, again.y - free.y) <= 1.5);

    await press(browser, "Snap: off");
    await until(browser, button("Snap: on"));
    const snapped = await placesIn(browser);
    for (const { x, y } of Object.values(snapped)) assert(x % 20 === 0 && y % 20 === 0);
    await press(browser, "Tidy up");
    await nap(500);
  });

  test(`${name}: a change from another editor shows, and nothing jumps`, async () => {
    // Nobody can change the files of one that is served elsewhere.
    if (!served.change) return;
    await open(browser);
    await click(browser, '[data-card="numbered"]');
    await browser.js(`document.querySelector('[role="tab"][id$="Code"]').click() ?? 1`);
    await until(browser, `document.querySelector(".body .cm-content")?.textContent.includes("order by day")`);
    await browser.js(`${button("+")}.click() ?? 1`);
    const view = `document.querySelector(".world").style.transform`;
    const [before, places] = [await browser.js<string>(view), await placesIn(browser)];

    served.change("numbered.sql", (text) => text.replace("order by day", "order by day desc"));
    await until(browser, `document.querySelector(".body .cm-content")?.textContent.includes("day desc")`);
    // Half a sentence: the mistake shows, and the board is still there.
    const good = readFileSync(join(served.folder!, "numbered.sql"), "utf8");
    served.change("numbered.sql", () => "selec");
    await until(browser, `document.querySelector(".mistakes")?.textContent.includes("numbered")`);
    assert.equal(await browser.js(`document.querySelectorAll("[data-card]").length`), 5);
    assert.equal(await text(browser, ".step h2"), "numbered");
    served.change("numbered.sql", () => good);
    await until(browser, `document.querySelector(".mistakes") === null`);
    // A project file with a mistake has no name that can be read, so the last one stays.
    const title = await text(browser, "h1");
    const project = readFileSync(join(served.folder!, "cakrawala.toml"), "utf8");
    try {
      served.change("cakrawala.toml", () => `${project}\n[nodes.half`);
      await until(browser, `document.querySelector(".mistakes")?.textContent.includes("cakrawala.toml")`);
      assert.equal(await text(browser, "h1"), title);
    } finally {
      served.change("cakrawala.toml", () => project);
    }
    await until(browser, `document.querySelector(".mistakes") === null`);
    // The code is read again, and there is no editor until it came.
    await until(browser, `document.querySelector(".body .cm-content")?.textContent.includes("day desc")`);
    assert.equal(await browser.js(view), before);
    assert.deepEqual(await placesIn(browser), places);
    served.change("numbered.sql", (text) => text.replace("day desc", "day"));

    // Somebody else moved a card, and Git could not merge another one.
    const layout = join(served.folder!, "layout");
    try {
      served.change("layout/total.toml", () => 'after = "numbered"\nby = [40, 9]\n');
      await until(browser, `document.querySelector('[data-card="total"]').offsetLeft > ${places.total!.x + 100}`);
      served.change("layout/total.toml", () => "<<<<<<< ours\nby = [1, 1]\n");
      await until(browser, `document.querySelector(".panel").textContent.includes("not merged")`);
      assert.deepEqual(await placesIn(browser), places);
    } finally {
      rmSync(layout, { recursive: true });
    }
    await until(browser, `!document.querySelector(".panel").textContent.includes("not merged")`);
  });
}
