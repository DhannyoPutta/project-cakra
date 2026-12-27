// What an agent proposes, on the board: hearing about it, what it would do, taking some of it,
// and refusing the rest.

import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { browsers, nap, type Browser } from "./browser.ts";
import { click, tab, text, until } from "./hands.ts";
import { codeOf, HOSTILE, offered, OTHER_OFFER, putBack, runAll, serveProject, type Served } from "./project.ts";

const HERE = ".proposals";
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
    const button = `[...document.querySelectorAll(${JSON.stringify(`${where} button`)})].find((one) => one.textContent === ${JSON.stringify(words)} && !one.disabled)`;
    await until(browser, button, `${words} in ${where}`);
    await browser.js(`(${button}.scrollIntoView({ block: "nearest" }), ${button}.id = "pressed", 1)`);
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
  const open = async () => {
    await browser.open("about:blank", 1400, 1500);
    await browser.open(served.address, 1400, 1500);
    await until(browser, `document.querySelector("[data-card]")`);
    await click(browser, ".proposals-line button");
    await until(browser, `document.querySelector(".proposals")`);
  };
  const choose = async (name: string) => {
    // There is nothing to choose if only one is left.
    await browser.js(`(() => {
      const it = document.querySelector('[aria-label="Proposal"]');
      if (!it) return 1;
      Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "value").set.call(it, ${JSON.stringify(name)});
      it.dispatchEvent(new Event("change", { bubbles: true }));
      return 1;
    })()`);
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
    await has(".proposals-line", "Your agent proposes 2 changes: louder and robust.Look at them");
    await has(`[data-card="total"] .mark`, "changed by robust");
    assert.equal(await browser.js(`document.querySelector('[data-card="daily"] .mark') === null`), true);
    assert.equal(await browser.js(`document.querySelector('${tab("Proposals")}').ariaSelected`), "true");
  });

  test(`${name}: what it would do is shown, and nothing of it is read as HTML`, async () => {
    await open();
    await choose("robust");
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
    await choose("louder");
    await has(`${HERE} .facts`, "1 new thing that it would do on your computer");
    await has(`${HERE} .wants`, "echo hello");
    await has(step("said"), "a new step");
    await has(HERE, "[nodes.said]");
  });

  test(`${name}: choosing another proposal leaves the keyboard where it is`, async () => {
    await open();
    await browser.js(`(document.querySelector('[aria-label="Proposal"]').focus(), 1)`);
    await choose("louder");
    assert.equal(await browser.js(`document.activeElement.ariaLabel`), "Proposal");
  });

  test(`${name}: long lines go on below, and none runs out of view`, async () => {
    await open();
    await choose("robust");
    await browser.open("about:blank", 700, 1500);
    await browser.open(served.address, 700, 1500);
    await until(browser, `document.querySelector("[data-card]")`);
    await click(browser, ".proposals-line button");
    await until(browser, `document.querySelector(".proposals")`);
    await choose("robust");
    await has(`${step("best")} [data-is="new"]`, HOSTILE);
    const isWhole = `[...document.querySelectorAll(".proposals .lines")].every((one) => one.scrollWidth <= one.clientWidth)`;
    assert.equal(await browser.js(isWhole), true);
  });

  test(`${name}: a reason that is typed stays when another tab shows`, async () => {
    await open();
    await choose("robust");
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
    await choose("robust");
    await click(browser, `${step("total")} input`);
    await has(".answer", "Take 1 step");
    await served.propose([OTHER_OFFER]);
    await has(`${HERE} .again`, "Your agent changed this proposal since you looked at it.");
    await has(`${HERE} blockquote`, "I also left out the empty days.");
    assert.equal(await browser.js(`document.querySelector(".answer")`), null);
    await press(".again", "Look at it again");
    // What was left out stays out.
    await has(".answer", "Take 1 step");
    assert.equal(await browser.js(`document.querySelector('${step("total")} input').checked`), false);
    assert.equal(await browser.js(`document.querySelector(".proposals").closest("[role=tabpanel]").scrollTop`), 0);
  });

  test(`${name}: only the ticked step is taken, and the way back is shown`, async () => {
    await open();
    await choose("robust");
    await press(HERE, "Refuse…");
    await has(".refusal", "Refuse robust for good?");
    await browser.key("Escape");
    await until(browser, `!document.querySelector(".refusal")`);
    await has(".answer", "Take 2 steps");
    await click(browser, `${step("best")} input`);
    await press(".answer", "Take 1 step");
    await has(`${HERE} [role="status"]`, "total.sql changed.");
    await has(`${HERE} .command`, "total.sql");
    // In newer versions of Chrome, scrolling gives something back.
    await press(`${HERE} [role="status"]`, "Close");
    await until(browser, `document.querySelector(".proposals") && !document.querySelector('.proposals [role="status"]')`);
    assert((await codeOf(served.address, "total")).startsWith(MEDIAN));
    assert(!(await codeOf(served.address, "best")).includes("min(day)"));
    // The rest still waits.
    await choose("robust");
    await has(".answer", "Take 1 step");
    await has(HERE, "You took total already.");
    await until(browser, `!document.querySelector('[data-card="total"] .mark')`);
    await has(`[data-card="best"] .mark`, "changed by robust");
  });

  test(`${name}: a refused one is gone`, async () => {
    await open();
    await choose("robust");
    await press(HERE, "Refuse…");
    await until(browser, `document.activeElement.matches(".refusal input")`);
    await type("The last day is right.");
    await press(".refusal", "Refuse it");
    await has(".toast:not([data-empty])", "robust is refused. Your agent reads your reason when it looks again.");
    await has(".proposals-line", "Your agent proposes a change: louder.");
    await has(`${HERE} blockquote`, "It says more.");
    assert.equal(await browser.js(`document.querySelector('[data-card="best"] .mark') === null`), true);
    assert(!(await codeOf(served.address, "best")).includes("min(day)"));
  });
}
