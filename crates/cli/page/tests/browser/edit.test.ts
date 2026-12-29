// Changing the code of a step on the board.

import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { browsers, nap, type Browser } from "./browser.ts";
import { click, tab, text, until } from "./hands.ts";
import { codeOf, putBack, serveProject, writeCode, type Served } from "./project.ts";

const CODE = ".editor .cm-content";
const lines = (browser: Browser, where = CODE) =>
  browser.js<string[]>(`[...document.querySelectorAll(${JSON.stringify(`${where} .cm-line`)})].map((line) => line.textContent)`);
/** Which version was kept, and the way back. */
const KEPT = ".step .part-message[data-is=news]";
const isSaved = `document.querySelector(".step [role=status]")?.textContent === "Saved"`;
const type = async (browser: Browser, words: string) => {
  for (const letter of words) await browser.key(letter);
};
/** The computed style of the first element that has exactly this text. */
const colour = (browser: Browser, word: string) =>
  browser.js<string>(`getComputedStyle([...document.querySelectorAll("${CODE} span")].find((one) => one.textContent === "${word}")).color`);

for (const { name, start } of browsers) {
  let browser: Browser;
  let served: Served;
  before(async () => {
    served = await serveProject("EDIT");
    browser = await start();
  });
  after(async () => {
    await browser.close();
    served.close();
  });

  const open = async (step: string) => {
    await browser.open("about:blank", 1440, 900);
    await browser.open(served.address, 1440, 900);
    await until(browser, `document.querySelector("[data-card]")`);
    await show(step);
  };
  const show = async (step: string) => {
    await click(browser, `[data-card="${step}"]`);
    await click(browser, tab("Code"));
  };
  const inFile = async (step: string, isSo: (text: string) => boolean) => {
    for (let tries = 0; ; tries += 1) {
      const now = await codeOf(served.address, step);
      if (isSo(now)) return now;
      assert(tries < 100, now);
      await nap(50);
    }
  };
  /** Clicks behind the last letter of the first line. */
  const clickIn = async () => {
    const place = await browser.js<{ x: number; y: number }>(
      `(({ right, y, height }) => ({ x: right - 20, y: y + height / 2 }))(document.querySelector("${CODE} .cm-line").getBoundingClientRect())`,
    );
    await browser.mouse("down", place.x, place.y);
    await browser.mouse("up", place.x, place.y);
    await until(browser, `document.activeElement?.matches("${CODE}")`);
  };

  test(`${name}: code is saved when nobody types any more, and Ctrl-Z takes it back`, async () => {
    await writeCode(served.address, "first", "SELECT 1 AS n\n");
    await putBack(served.address);
    await open("first");
    await until(browser, isSaved);
    assert.deepEqual(await lines(browser), ["SELECT 1 AS n", ""]);
    // Its styles are there, although the page may use none but its own.
    assert.equal(await colour(browser, "SELECT"), "rgb(91, 157, 236)");
    assert.equal(await browser.js(`getComputedStyle(document.querySelector(".cm-gutters")).position`), "sticky");
    await clickIn();
    // The letter that hides the panel is only a letter here.
    await type(browser, ", 2 AS p");
    assert.equal(await browser.js(`document.querySelector(".step [role=status]").textContent`), "Saving…");
    assert.equal(await inFile("first", (text) => text.includes("p")), "SELECT 1 AS n, 2 AS p\n");
    await until(browser, isSaved);
    // The board looked at it by now, and nothing of that disturbs who types.
    await nap(1500);
    assert.equal(await browser.js(`document.activeElement.matches("${CODE}")`), true);
    await type(browser, "q");
    assert.equal((await lines(browser))[0], "SELECT 1 AS n, 2 AS pq");

    // Another card and back: Ctrl-Z still knows everything.
    await show("second");
    await until(browser, `document.querySelector("${CODE}")?.textContent.includes("FROM first")`);
    // It was saved when the editor went away.
    assert.equal(await inFile("first", (text) => text.includes("pq")), "SELECT 1 AS n, 2 AS pq\n");
    await show("first");
    await until(browser, `document.querySelector("${CODE}")?.textContent.includes("pq")`);
    await clickIn();
    for (let i = 0; i < 6 && (await lines(browser))[0] !== "SELECT 1 AS n"; i += 1) await browser.control("z");
    assert.equal((await lines(browser))[0], "SELECT 1 AS n");
    await browser.control("s");
    assert.equal(await inFile("first", (text) => !text.includes("p")), "SELECT 1 AS n\n");
  });

  test(`${name}: the keyboard gets in and out of the code`, async () => {
    await open("told");
    await until(browser, isSaved);
    assert.equal(await text(browser, ".code-of-step .run"), "bash nodes/told.sh");
    await clickIn();
    await browser.key("Tab");
    assert.equal(await browser.js(`document.activeElement.matches("${CODE}")`), true);
    await browser.control("z");
    await browser.key("Escape");
    await browser.key("Tab");
    assert.equal(await browser.js(`document.activeElement.matches("${CODE}")`), false);
    assert.equal(await inFile("told", () => true), "echo told\n");

    // Without a file of its own there is nothing to type in.
    await show("said");
    await until(browser, `document.querySelector(".code-of-step .run")?.textContent === "echo hello"`);
    assert.equal(await browser.js(`document.querySelector("${CODE}")`), null);
    assert.equal(await text(browser, ".step [role=status]"), "");
  });

  test(`${name}: a run has what was typed last`, async () => {
    await writeCode(served.address, "first", "SELECT 1 AS n\n");
    await open("first");
    await until(browser, isSaved);
    await clickIn();
    await type(browser, ", 7 AS typed");
    await click(browser, tab("Result"));
    await click(browser, ".body :is(.part-message, .part-empty) .part-button");
    if (await browser.js(`Boolean(document.querySelector(".ask"))`)) {
      await nap(700);
      await click(browser, ".ask [data-kind=main]");
    }
    await until(browser, `document.querySelector(".body th:nth-child(2)")?.textContent.includes("typed")`);
  });

  test(`${name}: of two changes the user chooses one, and the other one is kept`, async () => {
    for (const [button, kept] of [[1, "mine"], [2, "theirs"]] as const) {
      await writeCode(served.address, "first", "SELECT 1 AS n\n-- end\n");
      await open("first");
      await until(browser, isSaved);
      // Without anything typed, a change from outside only shows.
      await writeCode(served.address, "first", "SELECT 2 AS n\n-- end\n");
      await until(browser, `document.querySelector("${CODE} .cm-line").textContent === "SELECT 2 AS n"`);
      await clickIn();
      await type(browser, ", 'mine'");
      await writeCode(served.address, "first", "SELECT 'theirs' AS n\n-- end\n");
      await until(browser, `document.querySelector(".choice")`);
      assert.equal(await text(browser, ".step [role=status]"), "Not saved");
      assert.deepEqual(await lines(browser, ".both section:first-child .cm-content"), ["SELECT 2 AS n, 'mine'", "-- end", ""]);
      assert.equal(await browser.js(`document.querySelectorAll(".both .cm-differs").length`), 2);
      assert.equal(await text(browser, ".both section:last-child .cm-differs"), "SELECT 'theirs' AS n");
      assert((await codeOf(served.address, "first")).includes("theirs"));
      // Whoever closes the window now is asked first.
      const leave = `((event) => (window.dispatchEvent(event), event.defaultPrevented))(new Event("beforeunload", { cancelable: true }))`;
      assert.equal(await browser.js(leave), true);
      await click(browser, `.both section:nth-child(${button}) button`);
      await until(browser, isSaved);
      assert((await lines(browser))[0]!.includes(kept));
      assert.equal(await browser.js(leave), false);
      assert((await codeOf(served.address, "first")).includes(kept));
      // The other one is one click away, and so is this one again.
      const other = kept === "mine" ? "theirs" : "mine";
      for (const one of [other, kept]) {
        await click(browser, `${KEPT} button`);
        await inFile("first", (text) => text.includes(one));
        await until(browser, `document.querySelector("${CODE} .cm-line").textContent.includes("${one}")`);
        await until(browser, isSaved);
      }
      await clickIn();
      await type(browser, " ");
      assert.equal(await browser.js(`document.querySelector("${KEPT}")`), null);
      await until(browser, isSaved);
    }
  });

  test(`${name}: code of a step that is gone holds up no run`, async () => {
    if (!served.change) return;
    const run = async () => {
      await click(browser, tab("Result"));
      await until(browser, `document.querySelector(".body :is(.part-message, .part-empty) .part-button")`);
      await click(browser, ".body :is(.part-message, .part-empty) .part-button");
      await nap(700);
    };
    await writeCode(served.address, "first", "SELECT 1 AS n\n");
    await writeCode(served.address, "second", "SELECT n + 1 AS n FROM first\n");
    await open("second");
    await until(browser, isSaved);
    await clickIn();
    await type(browser, ", 'mine'");
    await writeCode(served.address, "second", "SELECT n + 2 AS n FROM first\n");
    await until(browser, `document.querySelector(".choice")`);
    // Two versions wait for an answer, and nobody should get the result of the wrong one.
    await run();
    assert.equal(await browser.js(`document.querySelector(".ask") !== null`), true);
    await browser.key("Escape");

    let whole = "";
    served.change("cakrawala.toml", (text) => {
      whole = text;
      return text.replace(/\[nodes\.second\][^[]*(?:\[[^[]*)?(?=\[nodes\.told\])/, "");
    });
    await until(browser, `!document.querySelector('[data-card="second"]')`);
    await writeCode(served.address, "first", "SELECT 41 + 1 AS n\n");
    await click(browser, `[data-card="first"]`);
    await run();
    await until(browser, `document.querySelector(".body td")?.textContent === "42"`);
    served.change("cakrawala.toml", () => whole);
    await until(browser, `document.querySelector('[data-card="second"]')`);
  });

  test(`${name}: a mistake can be corrected where it was made`, async () => {
    await writeCode(served.address, "first", "SELECT 1 AS n\n");
    await open("first");
    await until(browser, isSaved);
    await clickIn();
    await type(browser, "; SELECT 2");
    await until(browser, `document.querySelector(".mistakes")`);
    assert.equal((await lines(browser))[0], "SELECT 1 AS n; SELECT 2");
    await until(browser, isSaved);
    // The project does not load now, but what another editor does still shows.
    await writeCode(served.address, "first", "SELECT 1 AS n; SELECT 3\n");
    await until(browser, `document.querySelector("${CODE} .cm-line").textContent.endsWith("3")`);
    await clickIn();
    for (let i = 0; i < "; SELECT 3".length; i += 1) await browser.key("Backspace");
    await until(browser, `!document.querySelector(".mistakes")`);
  });
}
