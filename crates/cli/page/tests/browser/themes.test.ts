// How the board looks: the theme and what is behind the cards. A choice shows at once, loses
// nothing, and is still there the next time.

import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { browsers, nap, type Browser } from "./browser.ts";
import { click, still, tab, text, until } from "./hands.ts";
import { putBack, serveProject, type Served } from "./project.ts";
import { themes } from "../../src/wear.ts";

const BUTTON = `[aria-label="How the board looks"]`;
const field = (name: string) => `.part-popup label:has([aria-label="${name}"])`;
const line = (words: string) => `[...document.querySelectorAll(".part-popup [role=radiogroup] label")].find((line) => line.textContent === "${words}")`;
const rgb = (hex: string) => `rgb(${[1, 3, 5].map((at) => Number.parseInt(hex.slice(at, at + 2), 16)).join(", ")})`;
const behind = `getComputedStyle(document.querySelector(".canvas")).backgroundColor`;
const panel = `getComputedStyle(document.querySelector(".top")?.closest(".panel") ?? document.querySelector(".panel")).backgroundColor`;
/** Until the server gives the page with these words at its first tag. While charts are read, that can
 * take a moment. */
const kept = async (served: Served, words: string) => {
  const [address] = served.address.split("#");
  for (let tries = 0; !(await (await fetch(address!)).text()).slice(0, 200).includes(words); tries += 1) {
    assert(tries < 100, `never kept: ${words}`);
    await nap(100);
  }
};

/** Presses the line with these words. */
const pick = async (browser: Browser, words: string) => {
  await browser.js(`(${line(words)}.setAttribute("data-wanted", ""), 1)`);
  await click(browser, "[data-wanted]");
  await browser.js(`(document.querySelector("[data-wanted]").removeAttribute("data-wanted"), 1)`);
};

for (const { name, start } of browsers) {
  let browser: Browser;
  let served: Served;
  const open = async () => {
    await browser.open("about:blank", 1500, 1000);
    await browser.open(served.address, 1500, 1000);
    await until(browser, `document.querySelector("[data-card]")`);
  };
  before(async () => {
    served = await serveProject("CHARTS", true);
    await putBack(served.address);
    browser = await start();
    await open();
  });
  after(async () => {
    await browser.close();
    served.close();
  });

  test(`${name}: the light theme shows at once, also in a chart, and nothing begins anew`, async () => {
    assert.equal(await browser.js(behind), rgb(themes.dark.canvases["Charcoal"].back));
    await click(browser, tab("Views"));
    // Its colours are worked out by the page.
    const cell = `[...document.querySelectorAll(".views .part-answers path")].find((path) => /^#|^rgb/.test(path.getAttribute("fill") ?? path.style.getPropertyValue("fill")))`;
    await until(browser, cell);
    const paint = `getComputedStyle(${cell}).fill`;
    const before = await browser.js<string>(paint);
    await browser.js(`(window.card = document.querySelector(".views .view-card"), 1)`);
    await click(browser, BUTTON);
    assert.equal(await browser.js(`document.activeElement.className`), "part-popup");
    await pick(browser, "Light");
    await until(browser, `${behind} === "${rgb(themes.light.canvases["Silver"]!.back)}"`);
    assert.equal(await browser.js(panel), rgb(themes.light.colours.panel));
    assert.notEqual(await browser.js(paint), before);
    assert.equal(await browser.js(`window.card === document.querySelector(".views .view-card")`), true);
    // It stays open for the next choice.
    assert.equal(await browser.js(`document.querySelectorAll(".part-popup").length`), 1);
  });

  test(`${name}: each theme remembers what is behind its cards`, async () => {
    await click(browser, field("Sky"));
    await until(browser, `${behind} === "${rgb(themes.light.canvases["Sky"]!.back)}"`);
    assert.equal(await text(browser, ".part-swatches small"), "Sky");
    await pick(browser, "Dark");
    await until(browser, `${behind} === "${rgb(themes.dark.canvases["Charcoal"].back)}"`);
    await click(browser, field("Navy"));
    await until(browser, `${behind} === "${rgb(themes.dark.canvases["Navy"].back)}"`);
    await pick(browser, "Light");
    await until(browser, `${behind} === "${rgb(themes.light.canvases["Sky"]!.back)}"`);
    // The arrow keys go from one colour to the next.
    await browser.js(`(document.querySelector('.part-popup [aria-label="Sky"]').focus(), 1)`);
    await browser.key("ArrowRight");
    await until(browser, `${behind} === "${rgb(themes.light.canvases["Sand"]!.back)}"`);
  });

  test(`${name}: an own colour gets lines that can be seen, and all of it is there the next time`, async () => {
    await browser.js(`((picker) => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(picker, "#24403a");
      picker.dispatchEvent(new Event("input", { bubbles: true }));
      return 1;
    })(document.querySelector('.part-popup [type="color"]'))`);
    await until(browser, `${behind} === "${rgb("#24403a")}"`);
    assert.equal(await text(browser, ".part-swatches small"), "Own colour, #24403a");
    const wire = `getComputedStyle(document.documentElement).getPropertyValue("--canvas-wire")`;
    assert.notEqual(await browser.js(wire), themes.light.canvases["Silver"]!.wire);
    await kept(served, 'data-theme="light" data-dark="Navy" data-light="#24403a"');
    await browser.key("Escape");
    assert.equal(await browser.js(`document.querySelector(".part-popup")`), null);
    assert.equal(await browser.js(`document.activeElement.getAttribute("aria-label")`), "How the board looks");
    await open();
    await still(browser);
    assert.equal(await browser.js(behind), rgb("#24403a"));
    assert.equal(await browser.js(panel), rgb(themes.light.colours.panel));
  });

  test(`${name}: it can be the same as on the computer`, async () => {
    await click(browser, BUTTON);
    await pick(browser, "Same as this computer");
    const isLight = await browser.js<boolean>(`matchMedia("(prefers-color-scheme: light)").matches`);
    await until(browser, `${panel} === "${rgb((isLight ? themes.light : themes.dark).colours.panel)}"`);
    // It is kept too if the page goes away at once.
    await open();
    await kept(served, 'data-theme="computer" data-dark="Navy" data-light="#24403a"');
  });
}
