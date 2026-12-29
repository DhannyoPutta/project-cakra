// Every ready-made part, with a real pointer on it. What the box says is compared with answers
// that are worked out by hand.

import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { browsers, nap, type Browser } from "./browser.ts";
import { EXAMPLES } from "./gallery.ts";
import { click, tab, text, until } from "./hands.ts";
import { putBack, serveProject, type Served } from "./project.ts";

for (const { name, start } of browsers) {
  let browser: Browser;
  let served: Served;
  before(async () => {
    served = await serveProject("CHARTS", true);
    await putBack(served.address);
    browser = await start();
    await browser.open(served.address, 1500, 1500);
    await until(browser, `document.querySelector("[data-card]")`);
    await click(browser, tab("Views"));
    await until(browser, `document.querySelectorAll(".views .view-card").length === ${EXAMPLES.length}`);
  });
  after(async () => {
    await browser.close();
    served.close();
  });

  EXAMPLES.forEach(({ title, about, now, legend, says, points = [] }, i) => {
    test(`${name}: ${title} says what is under the pointer`, async () => {
      const card = `.views .view-card:nth-child(${i + 1})`;
      const chart = `${card} .part-answers`;
      if (says !== undefined) {
        await until(browser, `document.querySelector("${card} .part-large")`, `${title}: ${await text(browser, card)}`);
        assert.equal(await browser.js(`document.querySelector("${card} .part-figure").textContent`), says);
        if (points.length === 0) return;
      }
      await until(browser, `document.querySelector("${chart}")`, `${title}: ${await text(browser, card)}`);
      if (about !== undefined) assert.equal(await text(browser, `${card} .part-about`), about);
      if (legend !== undefined) assert.equal(await text(browser, `${card} .part-legend`), legend);
      if (now !== undefined) assert.equal(await text(browser, `${card} .part-now`), now);
      await browser.js(`(document.querySelector("${chart}").scrollIntoView({ block: "center" }), 1)`);
      await nap(150);
      const box = await browser.js<{ x: number; y: number; width: number; height: number }>(
        `(({ x, y, width, height }) => ({ x, y, width, height }))(document.querySelector("${chart}").getBoundingClientRect())`,
      );
      for (const [across, down, told] of points) {
        await browser.mouse("move", box.x + box.width * across, box.y + box.height * down);
        const tip = `document.querySelector("${card} .part-tip")?.textContent`;
        await until(browser, `${tip} === ${JSON.stringify(told)}`, `${told} in ${await browser.js(tip)}`);
      }
      // Without a pointer, it is only a picture again.
      await browser.mouse("move", 5, 5);
      await until(browser, `!document.querySelector(".part-tip, .part-over")`);
      // The same words with the keyboard, also for a screen reader.
      await browser.js(`(document.querySelector("${chart}").focus(), 1)`);
      await browser.key("ArrowRight");
      await until(browser, `document.querySelector("${card} .part-tip")`);
      assert.notEqual(await browser.js(`document.querySelector("${chart}").ariaValueText`), "");
      await browser.js("(document.activeElement.blur(), 1)");
      assert.equal(await browser.js("window.isHtml"), undefined);
    });
  });

  test(`${name}: only a pointer that rests asks for the row of a point`, async () => {
    const chart = `.views .view-card:nth-child(${EXAMPLES.findIndex(({ title }) => title === "What else a point has") + 1}) .part-answers`;
    await until(browser, `document.querySelector("${chart}")`);
    await browser.js(`(document.querySelector("${chart}").scrollIntoView({ block: "center" }), 1)`);
    await nap(150);
    const box = await browser.js<{ x: number; y: number; width: number; height: number }>(
      `(({ x, y, width, height }) => ({ x, y, width, height }))(document.querySelector("${chart}").getBoundingClientRect())`,
    );
    const asked = () => browser.js<number>(`performance.getEntriesByType("resource").filter(({ name }) => name.endsWith("/figure/row")).length`);
    await browser.js("(performance.clearResourceTimings(), 1)");
    for (let i = 0; i <= 40; i += 1) await browser.mouse("move", box.x + (box.width * i) / 40, box.y + box.height * (0.7 - i / 80));
    await browser.mouse("move", 5, 5);
    await nap(500);
    assert.equal(await asked(), 0);
  });

  test(`${name}: a long name in a legend begins on the left and has its own room`, async () => {
    const card = `.views .view-card:nth-child(${EXAMPLES.findIndex(({ title }) => title === "Stacked") + 1})`;
    const { signs, isApart } = await browser.js<{ signs: number[]; isApart: boolean }>(`(() => {
      const legend = document.querySelector("${card} .part-legend");
      const all = [...legend.querySelectorAll("li")];
      const words = document.createRange();
      words.selectNodeContents(all.at(-1));
      return {
        signs: all.map((one) => Math.round(one.querySelector("i").getBoundingClientRect().x)),
        isApart: words.getBoundingClientRect().bottom <= legend.getBoundingClientRect().bottom,
      };
    })()`);
    assert.equal(signs[0], signs[1]);
    assert(isApart);
  });

  test(`${name}: a long note goes on below, also in a narrow panel`, async () => {
    const at = EXAMPLES.findIndex(({ note }) => note !== undefined);
    const fits = `(({ height, right }, card) => height > 30 && right <= card.right)(
      document.querySelector(".views .view-card:nth-child(${at + 1}) .card-note").getBoundingClientRect(),
      document.querySelector(".views .view-card:nth-child(${at + 1})").getBoundingClientRect())`;
    assert(await browser.js(fits));
    await browser.open(served.address, 560, 1500);
    await until(browser, `document.querySelector(".views .card-note")`);
    assert(await browser.js(fits));
  });
}
