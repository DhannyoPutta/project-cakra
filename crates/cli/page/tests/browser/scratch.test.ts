// Trying a few lines on the results of a project, without changing it.

import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { browsers, nap, type Browser } from "./browser.ts";
import { click, tab, text, until } from "./hands.ts";
import { HOSTILE, linesOf, putBack, serveProject, type Served } from "./project.ts";

const TRY = ".try:last-of-type";
const CODE = `${TRY} .cm-content`;
const MORE = ".tries > .part-button";
const FOOT = `${TRY} > .line:last-child`;

for (const { name, start } of browsers) {
  let browser: Browser;
  let served: Served;
  before(async () => {
    served = await serveProject("TRY", true);
    await putBack(served.address);
    browser = await start();
  });
  after(async () => {
    await browser.close();
    served.close();
  });

  const open = async () => {
    await browser.open("about:blank", 1440, 1200);
    await browser.open(served.address, 1440, 1200);
    await until(browser, `document.querySelector("[data-card]")`);
    await click(browser, tab("Scratchpad"));
    await until(browser, `document.querySelector("${MORE}")`);
  };
  const type = async (words: string) => {
    for (const letter of words) await browser.key(letter === "\n" ? "Enter" : letter);
  };
  /** Scrolls to it, and waits until nothing above it moves it any more. */
  const see = async (where: string) => {
    const place = `(() => {
      const it = document.querySelector(${JSON.stringify(where)});
      it?.scrollIntoView({ block: "center" });
      return it ? it.getBoundingClientRect().y : null;
    })()`;
    let [before, now]: (number | null)[] = [null, null];
    for (let tries = 0; now === null || before !== now; tries += 1) {
      assert(tries < 40, `never still: ${where}`);
      before = now;
      await nap(150);
      now = await browser.js<number | null>(place);
    }
    await click(browser, where);
  };
  const press = async (where: string, words: string) => {
    const button = `[...document.querySelectorAll(${JSON.stringify(`${where} button`)})].find((one) => one.textContent === ${JSON.stringify(words)})`;
    await until(browser, `(window.pressed = ${button})`);
    await browser.js(`(window.pressed.id = "pressed", 1)`);
    await see("#pressed");
    await browser.js(`(window.pressed.removeAttribute("id"), 1)`);
  };
  const another = async (language: 1 | 2 = 1) => {
    const many = await browser.js<number>(`document.querySelectorAll(".try").length`);
    await see(MORE);
    await until(browser, `document.querySelectorAll(".try").length === ${many + 1}`);
    await until(browser, `document.activeElement?.matches("${CODE}")`, "the cursor in the new one");
    // It begins with the language of the last one.
    await see(`${TRY} .part-one-of label:nth-child(${language})`);
    await until(browser, `document.querySelector("${CODE}")?.getAttribute("aria-label").includes("${language === 1 ? ".sql" : ".py"}")`);
    await see(CODE);
  };
  const has = async (where: string, words: string) => {
    for (let tries = 0; ; tries += 1) {
      const now = await text(browser, where);
      if (now.includes(words)) return;
      assert(tries < 100, `never ${words} in ${now}`);
      await nap(50);
    }
  };

  test(`${name}: light SQL answers while one types, and the project stays as it is`, async () => {
    await open();
    const cards = `document.querySelectorAll("[data-card]").length`;
    await another();
    await type("SELECT day, note\nFROM daily");
    await has(FOOT, "Reads daily. 30 rows, not saved.");
    await until(browser, `document.querySelectorAll("${TRY} tbody tr").length === 10`);
    assert.equal(await text(browser, `${TRY} td:last-child`), HOSTILE);
    assert.equal(await browser.js("window.isHtml"), undefined);
    assert.equal(await browser.js(`document.querySelector("${TRY} [data-kind=main]")`), null, "there is nothing to click");
    // Ctrl-Z takes back all that was typed without a pause.
    await nap(600);
    // A mistake says where it is, and the last answer stays.
    await type("x");
    await has(TRY, "Line 2: There is no result `dailyx`. Did you mean `daily`?");
    assert.equal(await browser.js(`document.querySelector("${TRY} .gave").dataset.old`), "true");
    assert.equal(await browser.js(`document.querySelector("${TRY} [data-kind=main]")`), null, "a click would not help");
    assert.equal(await browser.js(cards), 2);
    // It is all there after going somewhere else, and in another window.
    await click(browser, tab("Result"));
    await click(browser, tab("Scratchpad"));
    await has(CODE, "FROM dailyx");
    await see(CODE);
    await browser.control("z");
    await has(CODE, "FROM daily");
    await press(TRY, "20 more rows");
    await until(browser, `document.querySelectorAll("${TRY} tbody tr").length === 30`);
    await open();
    await has(CODE, "SELECT day, note");
    assert.equal((await text(browser, CODE)).includes("dailyx"), false);
  });

  test(`${name}: Python waits for a click, and shows what it prints and gives`, async () => {
    await open();
    await another(2);
    await type(`print("${HOSTILE.replaceAll(`"`, "'")}")\n1 + 1`);
    await has(FOOT, "Has not run yet.");
    await press(TRY, "Run");
    // Where there is no sandbox, the board asks first.
    await until(browser, `document.querySelector(".ask") || document.querySelector("${TRY} .gave")`);
    if (await browser.js(`document.querySelector(".ask") !== null`)) {
      await nap(700);
      await press(".ask", "Allow");
    }
    await until(browser, `document.querySelectorAll("${TRY} .gave pre").length === 2`);
    assert.equal(await text(browser, `${TRY} .gave pre`), HOSTILE.replaceAll(`"`, "'"));
    assert.equal(await text(browser, `${TRY} .gave pre:last-child`), "2");
    assert.equal(await browser.js("window.isHtml"), undefined);
    await see(CODE);
    await type("\nno");
    await until(browser, `document.querySelector("${TRY} .gave").dataset.old === "true"`);
    await press(TRY, "Run");
    await has(`${TRY} .gave`, "NameError: name 'no' is not defined");
  });

  test(`${name}: a try becomes a step, and another one is deleted after a question`, async () => {
    await open();
    await another();
    await type("SELECT max(cups) AS most FROM daily");
    await has(FOOT, "1 row, not saved.");
    await press(TRY, "Make it a step");
    await until(browser, `document.activeElement?.matches("${TRY} input")`);
    await type("most");
    await has(FOOT, "Gets daily. Its code goes into nodes/most.sql.");
    const many = await browser.js<number>(`document.querySelectorAll(".try").length`);
    await browser.key("Enter");
    await until(browser, `document.querySelector('[data-card="most"]')`);
    assert((await linesOf(served.address, "most")).includes(`code = "nodes/most.sql"\ninputs = ["daily"]`));
    // It is open, and light SQL runs by itself.
    await until(browser, `document.querySelector("tbody td")?.textContent === "6"`);
    await click(browser, tab("Scratchpad"));
    await until(browser, `document.querySelectorAll(".try").length === ${many - 1}`);

    await another();
    await type("SELECT 1");
    // Its answer moves the buttons.
    await has(FOOT, "1 row, not saved.");
    await press(TRY, "Delete");
    await has(FOOT, "Delete this try?");
    await press(FOOT, "Keep it");
    await press(TRY, "Delete");
    await has(FOOT, "Delete this try?");
    await press(FOOT, "Delete");
    await until(browser, `document.querySelectorAll(".try").length === ${many - 1}`);
  });
}
