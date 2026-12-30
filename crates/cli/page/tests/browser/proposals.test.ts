// What an agent proposes, on the board: hearing about it, what it would do, taking some of it,
// and refusing the rest.

import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { browsers, nap, type Browser } from "./browser.ts";
import { choose, click, tab, text, until } from "./hands.ts";
import { codeOf, HOSTILE, offered, OTHER_OFFER, putBack, runAll, serveProject, type Served } from "./project.ts";

const HERE = ".proposals";
const ANSWER = `${HERE} > .part-buttons`;
const step = (name: string) => `.proposals section[aria-label="${name}"]`;
const MEDIAN = "SELECT median(cups)";

for (const { name, start } of browsers) {
  let browser: Browser;
  let served: Served;
  before(async () => {
    served = await serveProject("OFFER");
    await putBack(served.address);
    // Boards that are served elsewhere have the proposals already.
    if (served.propose) {
      await runAll(served.address);
      await offered(served);
    }
    browser = await start();
  });
  after(async () => {
    await browser?.close();
    served?.close();
  });

  const press = async (where: string, words: string) => {
    const button = `[...document.querySelectorAll(${JSON.stringify(`${where} button`)})].find((one) => one.textContent === ${JSON.stringify(words)} && one.ariaDisabled !== "true")`;
    await until(browser, button, `${words} in ${where}`);
    await browser.js(`(${button}.scrollIntoView({ block: "nearest" }), ${button}.id = "pressed", 1)`);
    await click(browser, "#pressed");
    await browser.js(`(document.querySelector("#pressed")?.removeAttribute("id"), 1)`);
  };
  /** The box of a step, also one far below. */
  const tick = async (name: string) => {
    const box = `${step(name)} input`;
    await until(browser, `document.querySelector('${box}:enabled')`);
    await browser.js(`(document.querySelector('${box}').scrollIntoView({ block: "center" }), 1)`);
    await click(browser, box);
  };
  const has = async (where: string, words: string) => {
    for (let tries = 0; ; tries += 1) {
      const now = await text(browser, where);
      if (now.includes(words)) return;
      assert(tries < 200, `never ${words} in ${now}`);
      await nap(50);
    }
  };
  const open = async () => {
    await browser.open("about:blank", 1400, 1500);
    await browser.open(served.address, 1400, 1500);
    await until(browser, `document.querySelector("[data-card]")`);
    await click(browser, "[aria-label='Proposals of your agent'] button");
    await until(browser, `document.querySelector(".proposals")`);
  };
  const pick = async (name: string) => {
    // There is nothing to choose if only one is left.
    const list = '[role="combobox"][aria-label="Proposal"]';
    if (await browser.js(`document.querySelector('${list}') !== null`)) await choose(browser, list, name);
    await has(`${HERE} blockquote`, name === "robust" ? "The median is calmer." : "It says more.");
  };

  const type = (words: string) => browser.js(`(() => {
    const it = document.activeElement;
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(it, ${JSON.stringify(words)});
    it.dispatchEvent(new Event("input", { bubbles: true }));
    return 1;
  })()`);

  test(`${name}: the board tells about a proposal, and marks the steps`, async () => {
    await open();
    // The newest first, but the clock of a computer can go back between the two.
    await has("[aria-label='Proposals of your agent']", "Your agent proposes 2 changes: ");
    assert.match(await text(browser, "[aria-label='Proposals of your agent']"), /: (louder and robust|robust and louder)\.Look at them/);
    await has(`[data-card="total"] .mark`, "changed by robust");
    assert.equal(await browser.js(`document.querySelector('[data-card="daily"] .mark') === null`), true);
    assert.equal(await browser.js(`document.querySelector('${tab("Proposals")}').ariaSelected`), "true");
  });

  test(`${name}: what it would do is shown, and nothing of it is read as HTML`, async () => {
    await open();
    await pick("robust");
    await has(`${HERE} blockquote`, HOSTILE);
    await has(HERE, "Only this sentence is from the agent.");
    await has(`${HERE} .facts`, "Light before, light after");
    await has(`${HERE} .facts`, "9 → 4");
    await has(`${HERE} .facts`, "It starts no new program and reads no new file.");
    await has(`${step("total")} [data-is="gone"]`, "avg(cups)");
    await has(`${step("total")} [data-is="new"]`, "median(cups)");
    await has(`${step("best")} [data-is="new"]`, HOSTILE);
    assert.equal(await browser.js("window.isHtml"), undefined);
    assert.equal(await browser.js(`document.querySelector("from-project")`), null);
  });

  test(`${name}: a new program is named before anybody takes it`, async () => {
    await open();
    await pick("louder");
    await has(`${HERE} .facts`, "1 new thing that it would do on your computer");
    await has(`${HERE} .wants`, "echo hello");
    await has(step("said"), "a new step");
    await has(HERE, "[nodes.said]");
  });

  test(`${name}: a view shows its cards before and with the proposal, and a story its lines`, async () => {
    await open();
    await pick("louder");
    const week = step("The view week");
    const side = (row: number, name: string) => `${week} .before-after:nth-of-type(${row}) [aria-label="${name}"]`;
    await has(week, "view, 2 new cards, 1 card changed");
    await has(side(1, "Before"), "All cups");
    await has(side(1, "With this"), "Cups on average");
    await has(side(2, "Before"), "No such card.");
    await has(side(2, "With this"), HOSTILE);
    await until(browser, `document.querySelector('${side(2, "With this")} svg')`);
    // A ready-made part, with a look of its own.
    await until(browser, `document.querySelector('${side(3, "With this")} path.part-bars')`);
    await has(side(3, "With this"), `3${HOSTILE} 20`);
    await has(week, "Lines of views/week.toml");
    await has(step("The view words"), "a new view with 1 card");
    // The step comes only with this, so nothing is wrong with the card.
    await has(step("The view words"), "said comes with this proposal, and has a result after the next run.");
    await has(step("The story total"), "story changed");
    await has(`${step("The story total")} [data-is="gone"]`, "All days together.");
    await has(`${step("The story total")} [data-is="new"]`, HOSTILE);
    await has(HERE, "A view and a story run nothing, so they add no weight and no rights. Without the tick, they stay as they are.");
    await has(ANSWER, "Take 1 step, 2 views and 1 story");
    assert.equal(await browser.js("window.isHtml"), undefined);
    assert.equal(await browser.js(`document.querySelector("from-project")`), null);
    // The new step goes, and the view that shows it brings it back.
    await tick("said");
    await has(step("said"), "It comes along, because the view words needs it.");
    await tick("The view words");
    await has(ANSWER, "Take 1 view and 1 story");
    await has(`${HERE} .facts`, "It starts no new program and reads no new file.");
  });

  test(`${name}: choosing another proposal leaves the keyboard where it is`, async () => {
    await open();
    await browser.js(`(document.querySelector('[aria-label="Proposal"]').focus(), 1)`);
    await pick("louder");
    assert.equal(await browser.js(`document.activeElement.ariaLabel`), "Proposal");
  });

  test(`${name}: long lines go on below, and none runs out of view`, async () => {
    await open();
    await pick("robust");
    await browser.open("about:blank", 700, 1500);
    await browser.open(served.address, 700, 1500);
    await until(browser, `document.querySelector("[data-card]")`);
    await click(browser, "[aria-label='Proposals of your agent'] button");
    await until(browser, `document.querySelector(".proposals")`);
    await pick("robust");
    await has(`${step("best")} [data-is="new"]`, HOSTILE);
    const isWhole = `[...document.querySelectorAll(".proposals .lines")].every((one) => one.scrollWidth <= one.clientWidth)`;
    assert.equal(await browser.js(isWhole), true);
  });

  test(`${name}: a reason that is typed stays when another tab shows`, async () => {
    await open();
    await pick("robust");
    await press(HERE, "Refuse…");
    await until(browser, `document.activeElement.matches(".refusal input")`);
    await type("The last day");
    await click(browser, tab("Setup"));
    await until(browser, `!document.querySelector(".proposals")`);
    await click(browser, tab("Proposals"));
    await until(browser, `document.querySelector(".refusal input")?.value === "The last day"`);
  });

  test(`${name}: what the agent changes is read again before anybody answers it`, async () => {
    // Boards that are served elsewhere have no agent.
    if (!served.propose) return;
    await open();
    await pick("robust");
    await click(browser, `${step("total")} input`);
    await has(ANSWER, "Take 1 step");
    await served.propose([OTHER_OFFER]);
    await has(`${HERE} .again`, "Your agent changed this proposal since you looked at it.");
    await has(`${HERE} blockquote`, "I also left out the empty days.");
    assert.equal(await browser.js(`document.querySelector("${ANSWER}")`), null);
    await press(".again", "Look at it again");
    // What was left out stays out.
    await has(ANSWER, "Take 1 step");
    assert.equal(await browser.js(`document.querySelector('${step("total")} input').checked`), false);
    assert.equal(await browser.js(`document.querySelector(".proposals").closest("[role=tabpanel]").scrollTop`), 0);
  });

  test(`${name}: only the ticked step is taken, and the way back is shown`, async () => {
    await open();
    await pick("robust");
    await press(HERE, "Refuse…");
    await has(".refusal", "Refuse robust for good?");
    await browser.key("Escape");
    await until(browser, `!document.querySelector(".refusal")`);
    await has(ANSWER, "Take 2 steps");
    await click(browser, `${step("best")} input`);
    await press(ANSWER, "Take 1 step");
    await has(`${HERE} [role="status"]`, "total.sql changed.");
    await has(`${HERE} .command`, "total.sql");
    // In newer versions of Chrome, scrolling gives something back.
    await press(`${HERE} [role="status"]`, "Close");
    await until(browser, `document.querySelector(".proposals") && !document.querySelector('.proposals [role="status"]')`);
    assert((await codeOf(served.address, "total")).startsWith(MEDIAN));
    assert(!(await codeOf(served.address, "best")).includes("min(day)"));
    // The rest still waits.
    await pick("robust");
    await has(ANSWER, "Take 1 step");
    await has(HERE, "You took total already.");
    await until(browser, `!document.querySelector('[data-card="total"] .mark')`);
    await has(`[data-card="best"] .mark`, "changed by robust");
  });

  test(`${name}: a refused one is gone`, async () => {
    await open();
    await pick("robust");
    await press(HERE, "Refuse…");
    await until(browser, `document.activeElement.matches(".refusal input")`);
    await type("The last day is right.");
    await press(".refusal", "Refuse it");
    await has(".part-toast:not([data-empty])", "robust is refused. Your agent reads your reason when it looks again.");
    await has("[aria-label='Proposals of your agent']", "Your agent proposes a change: louder.");
    await has(`${HERE} blockquote`, "It says more.");
    assert.equal(await browser.js(`document.querySelector('[data-card="best"] .mark') === null`), true);
    assert(!(await codeOf(served.address, "best")).includes("min(day)"));
  });

  test(`${name}: a view is taken without the rest, and stands in its tab`, async () => {
    await open();
    await pick("louder");
    await tick("said");
    await tick("The view words");
    await tick("The story total");
    await press(ANSWER, "Take 1 view");
    await has(`${HERE} [role="status"]`, "views/week.toml changed.");
    await click(browser, tab("Views"));
    await has(".views .cards", "Cups on average");
    await has(".views .cards", HOSTILE);
    assert.equal(await browser.js("window.isHtml"), undefined);
  });
}
