// The whole page in real browsers, on the real program.

import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { browsers, nap, type Browser } from "./browser.ts";
import { HOSTILE, ROWS, runAll, serveProject, type Served } from "./project.ts";

let served: Served;
before(async () => {
  served = await serveProject();
});
after(() => served?.close());

/** Asks the page until it says yes. */
async function until(browser: Browser, code: string, what = code) {
  for (let tries = 0; !(await browser.js(`Boolean(${code})`)); tries += 1) {
    assert(tries < 100, `never: ${what}`);
    await nap(50);
  }
}

const open = async (browser: Browser) => {
  await browser.open("about:blank", 1440, 900);
  await browser.open(served.address, 1440, 900);
  await until(browser, `document.querySelectorAll("[data-card]").length === 5`);
};

const text = (browser: Browser, where: string) =>
  browser.js<string>(`document.querySelector(${JSON.stringify(where)})?.textContent ?? ""`);

async function click(browser: Browser, where: string) {
  const { x, y } = await browser.js<{ x: number; y: number }>(
    `(({ x, y, width }) => ({ x: x + width / 2, y: y + 12 }))(
      document.querySelector(${JSON.stringify(where)}).getBoundingClientRect())`,
  );
  await browser.mouse("move", x, y);
  await browser.mouse("down", x, y);
  await browser.mouse("up", x, y);
}

const tab = (name: string) => `[role="tab"][id$="${name}"]`;

for (const { name, start } of browsers) {
  let browser: Browser;
  before(async () => {
    browser = await start();
  });
  after(() => browser.close());

  test(`${name}: a project is on the board before and after its run`, async () => {
    await open(browser);
    assert.equal(await browser.js(`document.querySelectorAll(".wires path").length`), 6);
    const words = `[...document.querySelectorAll(".wires text")].map((word) => word.textContent)`;
    assert.deepEqual((await browser.js<string[]>(words)).sort(), ["no", "yes"]);
    // The run was not started by the page, and it still shows.
    await runAll(served.address);
    await until(browser, `document.querySelector('[data-card="total"] .foot').textContent.startsWith("✓")`);
    // Cards grow when their values come, and the board still shows all of them.
    const below = `Math.max(...[...document.querySelectorAll("[data-card]")].map((card) =>
      card.getBoundingClientRect().bottom)) - document.querySelector(".canvas").getBoundingClientRect().bottom`;
    await until(browser, `${below} < 0`, "all cards are in view");
    assert.equal(await text(browser, `[data-card="nothing"] .foot > span`), "skipped");
    assert.equal(await text(browser, `[data-card="many"] .look`), "yes");
    // The value is read after the run, so it can come a moment later.
    await until(browser, `document.querySelector('[data-card="total"] .look')?.textContent === "1345"`);
  });

  test(`${name}: the panel shows the result, the code, the output and why`, async () => {
    await open(browser);
    await click(browser, `[data-card="numbered"]`);
    await until(browser, `document.querySelectorAll("tbody tr").length > 0`);
    assert.equal(await text(browser, ".step h2"), "numbered");
    assert.equal(await text(browser, "tbody td:last-child"), HOSTILE);
    assert((await text(browser, "thead th:last-child")).startsWith("<i>text</i>"));

    const rows = `document.querySelectorAll("tbody tr").length`;
    assert((await browser.js<number>(rows)) < ROWS, "not all rows at once");
    // The next rows come by themselves, without a gap and none twice.
    for (let tries = 0; (await browser.js<number>(rows)) < ROWS; tries += 1) {
      const end = `document.querySelector(".body").innerText.slice(-200)`;
      assert(tries < 100, `the rest of the rows never came: ${await browser.js(`${rows} + ${end}`)}`);
      await browser.js(`document.querySelector(".body").scrollTop = 1e6`);
      await nap(50);
    }
    // After another run, the rows stay where they are, and none is gone in between.
    await browser.js(`(window.fewest = ${ROWS}, new MutationObserver(() => {
      window.fewest = Math.min(window.fewest, ${rows});
    }).observe(document.querySelector(".body"), { childList: true, subtree: true })), 1`);
    const at = `document.querySelector(".body").scrollTop`;
    const before = await browser.js<number>(at);
    assert(before > 0);
    served.change();
    await runAll(served.address);
    await nap(1000);
    assert.equal(await browser.js("window.fewest"), ROWS);
    assert.equal(await browser.js(at), before);
    const days = `[...document.querySelectorAll("tbody td:first-child")].map((day) => +day.textContent)`;
    assert.deepEqual(await browser.js(days), Array.from({ length: ROWS }, (_, i) => i + 1));

    await click(browser, tab("Code"));
    await until(browser, `document.querySelector(".body pre")`);
    assert((await text(browser, ".body pre")).startsWith(`-- ${HOSTILE}`));
    await click(browser, tab("Output"));
    await until(browser, `document.querySelector(".body").textContent.includes("took")`);
    // With the keyboard to the next one.
    await browser.key("ArrowRight");
    await until(browser, `document.querySelector(${JSON.stringify(tab("Why"))}).ariaSelected === "true"`);
    await until(browser, `document.querySelector(".body .why")`);
  });

  test(`${name}: nothing of a project becomes HTML`, async () => {
    await open(browser);
    for (const card of ["sales", "numbered", "many", "total", "nothing"]) {
      await click(browser, `[data-card="${card}"]`);
      await until(browser, `document.querySelector(".step h2").textContent === "${card}"`);
      for (const part of ["Code", "Output", "Why", "Result"]) {
        if (!(await browser.js(`document.querySelector(${JSON.stringify(tab(part))}) !== null`))) continue;
        await click(browser, tab(part));
        await nap(100);
        assert.equal(await browser.js(`document.querySelectorAll("from-project, [onerror]").length`), 0);
      }
    }
    assert.equal(await browser.js("window.isHtml ?? null"), null);
  });

  test(`${name}: the page fits into the window`, async () => {
    await open(browser);
    const over = "document.documentElement.scrollHeight - innerHeight";
    assert.equal(await browser.js(over), 0);
  });
}
