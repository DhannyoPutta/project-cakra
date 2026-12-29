// Earlier runs of a project: the list, one of them on the board, two of them next to each
// other, and bringing one back.

import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { browsers, nap, type Browser } from "./browser.ts";
import { click, goTo, refusing, still, tab, text, until } from "./hands.ts";
import { allowAndRun, arrange, codeOf, HOSTILE, putBack, runAll, serveProject, writeCode, type Served } from "./project.ts";

const LINE = ".past-line";
const TOTAL = `[data-card="total"]`;
const run = (at: number) => `.history section:first-child li:nth-child(${at})`;
const OTHER = `SELECT day, cups * 10 AS cups, '${HOSTILE}' AS note FROM sales ORDER BY day\n`;

for (const { name, start } of browsers) {
  let browser: Browser;
  let served: Served;
  before(async () => {
    served = await serveProject("PAST");
    await putBack(served.address);
    await allowAndRun(served.address);
    await writeCode(served.address, "daily", OTHER);
    await runAll(served.address);
    browser = await start();
  });
  after(async () => {
    await browser?.close();
    served?.close();
  });

  const open = async () => {
    await browser.open("about:blank", 1400, 1300);
    await browser.open(served.address, 1400, 1300);
    await until(browser, `document.querySelector("[data-card]")`);
    await click(browser, tab("History"));
    await until(browser, `document.querySelector(".one-run")`);
  };
  const press = async (where: string, words: string) => {
    const button = `[...document.querySelectorAll(${JSON.stringify(`${where} button`)})].find((one) => one.textContent === ${JSON.stringify(words)} && !one.disabled)`;
    await until(browser, button, `${words} in ${where}`);
    await browser.js(`(${button}.id = "pressed", 1)`);
    await click(browser, "#pressed");
    await browser.js(`(document.querySelector("#pressed")?.removeAttribute("id"), 1)`);
  };
  const has = async (where: string, words: string) => {
    for (let tries = 0; ; tries += 1) {
      const now = await text(browser, where);
      if (now.includes(words)) return;
      assert(tries < 200, `never ${words} in ${now}`);
      await nap(50);
    }
  };
  const look = async (at: number) => {
    await click(browser, `${run(at)} .one-run`);
    await until(browser, `document.querySelector("${LINE}") && document.querySelector('${run(at)}[data-shown]')`);
  };

  test(`${name}: every run says what changed and how its values moved`, async () => {
    await open();
    await has(run(1), "daily.sql changed");
    await has(run(1), "total 12 → 120");
    await has(run(1), "light");
    await has(run(2), "First run");
    await has(".history .below", "2 runs");
    await has(".history .below", "of 5 GB");
  });

  test(`${name}: a click shows the project as it was, and nothing can change there`, async () => {
    await open();
    await has(TOTAL, "120");
    await look(2);
    await has(LINE, "You are looking at");
    await until(browser, `/12(?!0)/.test(document.querySelector('${TOTAL}').textContent)`);
    assert.equal(await browser.js(`[...document.querySelectorAll(".corner button")].some((one) => /Step|Tidy|Snap/.test(one.textContent))`), false);

    // The code of then, only to read.
    await click(browser, `[data-card="daily"]`);
    await click(browser, tab("Code"));
    await until(browser, `document.querySelector(".code-of-step .cm-content")`);
    await has(".code-of-step", "SELECT day, cups, ");
    assert.equal(await browser.js(`document.querySelector(".code-of-step .cm-content").isContentEditable`), false);
    assert.equal(await browser.js("window.isHtml"), undefined);
    assert.equal(await browser.js(`document.querySelector("from-project")`), null);

    // Neither the pointer nor the keyboard moves a card.
    const at = () => browser.js<string>(`document.querySelector('${TOTAL}').style.cssText`);
    await still(browser);
    const before = await at();
    await browser.js(`(document.querySelector('${TOTAL}').focus(), 1)`);
    await browser.key("ArrowDown");
    assert.equal(await at(), before);

    await press(LINE, "Back to now");
    await until(browser, `!document.querySelector("${LINE}")`);
    await has(TOTAL, "120");
    await until(browser, `document.activeElement.matches(".canvas")`);
    await has(".code-of-step", "cups * 10");
  });

  test(`${name}: a ready-made part shows what it showed in an earlier run`, async () => {
    // Both tabs next to each other, because a click on a run needs the list.
    await arrange(served.address, { is: "split", way: "column", sizes: [1, 1], parts: [
      { is: "cards" },
      { is: "split", way: "row", sizes: [1, 1], parts: [{ is: "tabs", tabs: ["History"] }, { is: "tabs", tabs: ["Views"] }] },
    ] });
    try {
      await open();
      await click(browser, tab("Views"));
      const chart = ".views .part-answers";
      await until(browser, `document.querySelector("${chart}")`);
      // What else its row has comes from the same run.
      await goTo(browser, chart, 2, `day 2cups40note${HOSTILE}`);
      await look(2);
      await until(browser, `document.querySelector("${chart}")`);
      await goTo(browser, chart, 2, `day 2cups4note${HOSTILE}`);
      assert.equal(await browser.js("window.isHtml"), undefined);
    } finally {
      await putBack(served.address);
    }
  });

  test(`${name}: two runs are compared, and others can be picked`, async () => {
    await open();
    await look(2);
    await press(LINE, "Compare with now");
    await until(browser, `document.querySelector(".compared")`);
    await has(".did", "daily.sql");
    await has(`.did [data-is="gone"]`, "SELECT day, cups, ");
    await has(`.did [data-is="new"]`, "cups * 10");
    await has(".came", "3 of 3 rows are different.");
    await has(".came .box:last-child", "total12120");
    assert.equal(await browser.js(`document.querySelector("from-project")`), null);
    // The newest one is the project now.
    await browser.js(`(() => {
      const it = document.querySelector('[aria-label="The first run"]');
      Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "value").set.call(it, it.options[0].value);
      it.dispatchEvent(new Event("change", { bubbles: true }));
      return 1;
    })()`);
    await has(".history", "Nothing is different");
    await press(".history", "All runs");
    await until(browser, `document.querySelector(".one-run")`);
  });

  test(`${name}: the question about a run does not come after somebody left it`, async () => {
    await open();
    await look(2);
    await browser.js(`(() => {
      const real = window.fetch;
      window.fetch = async (...all) => {
        const reply = await real(...all);
        if (String(all[0]).includes("/back")) {
          await new Promise((done) => setTimeout(done, 400));
          setTimeout(() => (window.isAnswered = 1), 200);
        }
        return reply;
      };
      return 1;
    })()`);
    await press(LINE, "Bring it back");
    await press(LINE, "Back to now");
    await until(browser, "window.isAnswered");
    assert.equal(await browser.js(`document.querySelector(".ask") === null`), true);
  });

  test(`${name}: a star and the limit are kept`, async () => {
    await open();
    const isOn = `document.querySelector('${run(2)} .star').ariaPressed === "true"`;
    const wasOn = await browser.js<boolean>(isOn);
    await click(browser, `${run(2)} .star`);
    await until(browser, `${isOn} !== ${wasOn}`);
    await press(".history .below", "Change the limit");
    await until(browser, `document.activeElement?.matches(".history form input")`);
    for (let i = 0; i < 6; i += 1) await browser.key("Backspace");
    for (const letter of "much") await browser.key(letter);
    await browser.key("Enter");
    await until(browser, `document.querySelector(".history form [role=alert]")`);
    for (let i = 0; i < 6; i += 1) await browser.key("Backspace");
    for (const letter of "7GB") await browser.key(letter);
    await browser.key("Enter");
    await has(".history .below", "of 7 GB");
    await open();
    await until(browser, `${isOn} !== ${wasOn}`);
    await has(".history .below", "of 7 GB");
  });

  test(`${name}: a run comes back, and what was there is in the history`, async () => {
    // This one never ran.
    const mine = OTHER.replace("* 10", "* 20");
    await writeCode(served.address, "daily", mine);
    await open();
    await look(2);
    await press(LINE, "Bring it back");
    await has(".ask", "daily.sql gets its old text.");
    await has(".ask", "nothing has to run");
    assert.equal(await browser.js(`document.activeElement.matches(".ask")`), true);
    await browser.key("Escape");
    await until(browser, `!document.querySelector(".ask")`);
    assert.equal(await codeOf(served.address, "daily"), mine);

    await press(LINE, "Bring it back");
    await press(".ask", "Bring it back");
    await until(browser, `!document.querySelector("${LINE}")`);
    await until(browser, `/12(?!0)/.test(document.querySelector('${TOTAL}').textContent)`);
    assert.doesNotMatch(await codeOf(served.address, "daily"), /\* 20/);
    await has(run(1), "What you had before you brought back run");
    // And back again.
    await look(1);
    await has(".past-line", "You are looking at");
    await press(LINE, "Bring it back");
    await press(".ask", "Bring it back");
    await until(browser, `!document.querySelector("${LINE}")`);
    assert.equal(await codeOf(served.address, "daily"), mine);
  });

  test(`${name}: a project that has a mistake from the start can go back to an earlier run`, async () => {
    const before = await codeOf(served.address, "daily");
    await writeCode(served.address, "daily", `${before.trim()}; SELECT 2\n`);
    // The first page can still see the project as it was before.
    for (let times = 0; times < 2; times += 1) {
      await browser.open("about:blank", 1400, 1000);
      await browser.open(served.address, 1400, 1000);
      await until(browser, `document.querySelector(".mistakes")`);
    }
    await has(".mistakes h2", "The project has a mistake");
    await has(".mistakes", "Repair the file in your editor");
    await has(".mistakes", "The cards appear as soon as it is right.");
    assert.doesNotMatch(await text(browser, ".mistakes"), /`|\bnode\b/);
    await has(".project-tab", "1 mistake");
    assert.equal(await browser.js(`document.querySelector('[aria-label="The whole project"]')`), null);
    assert.equal(await browser.js(`document.querySelector("h1").textContent.length > 0`), true);
    const tabs = await browser.js<string[]>(`[...document.querySelectorAll(".step [role=tab]")].map((one) => one.textContent)`);
    assert.deepEqual(tabs, ["Scratchpad", "Views", "History", "Proposals", "Terminal"]);
    for (const one of tabs) {
      await click(browser, tab(one));
      await until(browser, `document.querySelector(".step .body").textContent !== ""`, one);
      assert.equal(await browser.js(`document.querySelector(".step .body").textContent.includes("went wrong")`), false, one);
    }
    // What goes wrong is said here too.
    await refusing(browser, "/tries$", "Not now.");
    await click(browser, tab("Scratchpad"));
    await browser.js(`(document.querySelector(".tries .more").click(), 1)`);
    await until(browser, `[...document.querySelectorAll(".toast")].some((one) => one.textContent === "Not now.")`);
    await browser.js("(window.isRefusing = false, 1)");
    // An earlier run has cards, and without it there are none again.
    await click(browser, tab("History"));
    await until(browser, `document.querySelector(".one-run")`);
    await look(2);
    await until(browser, `document.querySelector('${TOTAL}')`);
    await press(LINE, "Back to now");
    await until(browser, `!document.querySelector("[data-card]") && document.querySelector(".mistakes")`);
    await until(browser, `document.activeElement.matches('[role="tab"]')`);
    // It comes back, and with it all cards.
    await look(2);
    await press(LINE, "Bring it back");
    await press(".ask", "Bring it back");
    await until(browser, `!document.querySelector("${LINE}") && !document.querySelector(".mistakes")`);
    await until(browser, `document.querySelector('${TOTAL}')`);
    await until(browser, `document.querySelectorAll(".step [role=tab]").length > 5`);
  });

  test(`${name}: a picture next to an older one is the one of now`, async () => {
    await writeCode(served.address, "daily", OTHER);
    await runAll(served.address);
    await open();
    // The first one of all, because it has a picture.
    await look(await browser.js<number>(`document.querySelectorAll(".one-run").length`));
    await press(LINE, "Compare with now");
    const now = `document.querySelector(".came figure:last-child img")?.src`;
    await until(browser, now);
    const before = await browser.js<string>(now);
    await writeCode(served.address, "daily", OTHER.replace("* 10", "* 30"));
    await runAll(served.address);
    await has(".came", "360");
    await until(browser, `${now} && ${now} !== ${JSON.stringify(before)}`);
  });
}
