// Pages of cards that explain the results of a project. They come from files in `views/`.

import assert from "node:assert/strict";
import { readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { after, before, test } from "node:test";
import { browsers, nap, type Browser } from "./browser.ts";
import { choose as pickFrom, click, tab, text, until } from "./hands.ts";
import { HOSTILE, putBack, serveProject, type Served } from "./project.ts";

const card = (at: number) => `.views .view-card:nth-child(${at})`;
const CHART = `${card(1)} [role="slider"]`;
const LAST = ".views .view-card:last-child";
const card1 = card(1);
const card3 = card(3);

for (const { name, start } of browsers) {
  let browser: Browser;
  let served: Served;
  before(async () => {
    served = await serveProject("VIEW", true);
    await putBack(served.address);
    browser = await start();
  });
  after(async () => {
    await browser.close();
    served.close();
  });

  const open = async () => {
    await browser.open("about:blank", 1500, 1500);
    await browser.open(served.address, 1500, 1500);
    await until(browser, `document.querySelector("[data-card]")`);
    await click(browser, tab("Views"));
    await until(browser, `document.querySelector(".views")`);
  };
  const type = async (words: string) => {
    for (const letter of words) await browser.key(letter);
  };
  /** Clicks a button with these words, wherever it has to scroll for that. */
  const press = async (where: string, words: string) => {
    const button = `[...document.querySelectorAll(${JSON.stringify(`${where} button`)})].find((one) => one.textContent === ${JSON.stringify(words)} && !one.disabled && !one.ariaDisabled)`;
    await until(browser, button, `${words} in ${where}`);
    await browser.js(`(${button}.id = "pressed", 1)`);
    await see("#pressed");
    await browser.js(`(document.querySelector("#pressed")?.removeAttribute("id"), 1)`);
  };
  const see = async (where: string) => {
    await browser.js(`(document.querySelector(${JSON.stringify(where)}).scrollIntoView({ block: "center" }), 1)`);
    await nap(150);
    await click(browser, where);
  };
  const choose = (words: string, value: string) => pickFrom(browser, `.card-form .part-list[aria-label="${words}"]`, value);
  const text1 = () => text(browser, card1);
  const has = async (where: string, words: string) => {
    for (let tries = 0; ; tries += 1) {
      const now = await text(browser, where);
      if (now.includes(words)) return;
      assert(tries < 200, `never ${words} in ${now}`);
      await nap(50);
    }
  };

  test(`${name}: a view shows results, and all of its texts are only text`, async () => {
    await open();
    assert.equal(await text(browser, ".views .bar h2"), HOSTILE);
    await has(`${card(1)} .large`, `406 ${HOSTILE}`);
    assert.equal(await text(browser, `${card(1)} .says`), HOSTILE);
    await until(browser, `document.querySelector('${CHART} path.part-line') && document.querySelector('${CHART} path.part-area')`);
    assert.equal(await browser.js("window.isHtml"), undefined);
    assert.equal(await browser.js(`document.querySelector(".views from-project")`), null);
    await has(`${card(2)} .few`, "2026-11-03");
    await has(card(2), "3 of 28 rows");
  });

  test(`${name}: a mistake is said with its line, and only on its card`, async () => {
    await open();
    await has(card(3), "Line 22: there is no step totl. Did you mean total?");
    await has(card(4), "Line 28: daily has no column cupps. Did you mean cups?");
    await has(`${card(1)} .large`, "406");
  });

  test(`${name}: the pointer and the arrow keys say what is at each place`, async () => {
    await open();
    await until(browser, `document.querySelector('${CHART} path')`);
    const [now, tip] = [`${card(1)} .part-now`, `${card(1)} .part-tip`];
    assert.equal(await text(browser, now), `28 NovemberLikely 27 to 29${HOSTILE} 28`);
    assert.equal(await browser.js(`document.querySelector('${tip}')`), null);
    const { x, y } = await browser.js<{ x: number; y: number }>(
      `(({ x, y }) => ({ x: x + 6, y: y + 40 }))(document.querySelector('${CHART}').getBoundingClientRect())`,
    );
    await browser.mouse("move", x, y);
    await has(tip, `1 November 2026Likely0 to 2${HOSTILE}1`);
    // The line below stays with the newest.
    await has(now, "28 November");
    assert.equal(await browser.js(`document.querySelectorAll('${CHART} circle').length`), 3);
    await browser.mouse("move", 5, 5);
    await until(browser, `!document.querySelector('${tip}')`);
    await browser.js(`(document.querySelector('${CHART}').focus(), 1)`);
    await browser.key("ArrowLeft");
    await has(tip, "28 November 2026");
    await browser.key("ArrowLeft");
    await has(tip, "27 November 2026");
    assert.match(await browser.js<string>(`document.querySelector('${CHART}').getAttribute("aria-valuetext")`), /^27 November 2026, Likely 26 to 28/);
  });

  test(`${name}: a press on a name leaves that one out, and the rest gets its room`, async () => {
    await open();
    await until(browser, `document.querySelector('${CHART} path.part-area')`);
    await press(card(1), "Likely");
    await until(browser, `!document.querySelector('${CHART} path.part-area')`);
    // One has to stay.
    await press(card(1), HOSTILE);
    await until(browser, `document.querySelector('${CHART} path.part-line')`);
    await press(card(1), "Likely");
    await until(browser, `document.querySelector('${CHART} path.part-area')`);
  });

  test(`${name}: a card is made, changed and deleted, and nothing typed is lost on the way`, async () => {
    await open();
    await press(".views", "+ View");
    await until(browser, `document.activeElement?.matches(".new-view input")`);
    await type(`Mine ${name}`);
    await browser.key("Enter");
    await has(".views", "This view is empty.");
    await press(".views", "+ Card");
    await until(browser, `document.activeElement?.matches(".card-form .text input")`);
    await type("Cups");
    await press(".card-form", "+ Line, bars, points or band");
    // It begins with time and the first number, and shows at once.
    await until(browser, `document.querySelector(".two .view-card path.part-line")`);
    await choose("How it is drawn", "bars");
    await until(browser, `document.querySelector(".two .view-card path.part-bars")`);
    await click(browser, tab("Scratchpad"));
    await click(browser, tab("Views"));
    assert.equal(await browser.js(`document.querySelector(".card-form .text input").value`), "Cups");
    await press(".card-form", "Add card");
    await until(browser, `!document.querySelector(".card-form")`);
    await has(`${LAST} h3`, "Cups");
    await until(browser, `document.querySelector("${LAST} path.part-bars")`);
    if (served.folder) {
      const file = readFileSync(join(served.folder, `views/mine_${name.toLowerCase()}.toml`), "utf8");
      assert.equal(file, `title = "Mine ${name}"\n\n[[card]]\ntitle = "Cups"\nacross = "day"\ndraw = [\n  { bars = "cups", from = "daily" },\n]\n`);
    }

    await see(`${LAST} .more`);
    await press(LAST, "Change");
    await until(browser, `document.activeElement?.matches(".card-form .text input")`);
    await browser.key("End");
    await type(" sold");
    await choose("Table", "daily");
    await press(".card-form", "Save card");
    await until(browser, `!document.querySelector(".card-form")`);
    await has(`${LAST} h3`, "Cups sold");

    await see(`${LAST} .more`);
    await press(LAST, "Delete");
    await has(LAST, "Delete this card?");
    await press(LAST, "Delete");
    await has(".views", "This view is empty.");
    await press(".views", "Delete this view");
    await has(".views .bar", HOSTILE);
  });

  test(`${name}: a ready-made part is found by a word, and its settings go into the file`, async () => {
    await open();
    await press(".views", "+ View");
    await until(browser, `document.activeElement?.matches(".new-view input")`);
    await type(`Made ${name}`);
    await browser.key("Enter");
    await has(".views", "This view is empty.");
    await press(".views", "+ Card");
    await press(".card-form", "+ Ready-made chart or table");
    await until(browser, `document.activeElement?.matches(".pick-one input")`);
    assert.equal(await browser.js(`[...document.querySelectorAll(".tile")].filter((one) => !one.querySelector("path")).length`), 0);
    await type("histogram");
    await until(browser, `document.querySelectorAll(".tile").length < 6 && document.querySelector(".tile")?.textContent === "Histogram"`);
    await browser.key("Enter");
    // The columns come by themselves, and the chart shows at once.
    await until(browser, `document.querySelector(".two .view-card path.part-bars")`);
    const bins = '.card-form input[aria-label="Bars"]';
    assert.equal(await browser.js(`document.querySelector('${bins}').placeholder`), "by itself");
    await click(browser, bins);
    await type("4");
    await press(".card-form", "Another part");
    await until(browser, `document.querySelector('.tile[aria-pressed="true"]')?.textContent === "Histogram"`);
    await browser.key("Escape");
    await until(browser, `document.querySelector('${bins}')?.value === "4"`);
    await press(".card-form", "Add card");
    await until(browser, `!document.querySelector(".card-form")`);
    await until(browser, `document.querySelector("${LAST} path.part-bars")`);
    if (served.folder) {
      const file = readFileSync(join(served.folder, `views/made_${name.toLowerCase()}.toml`), "utf8");
      assert.equal(file, `title = "Made ${name}"\n\n[[card]]\nshow = { part = "histogram", from = "daily", of = "cups", bins = 4 }\n`);
    }
    await see(`${LAST} .more`);
    await press(LAST, "Change");
    await until(browser, `document.querySelector('${bins}')?.value === "4"`);
    await press(".card-form", "Without it");
    await until(browser, `document.querySelector(".card-form")?.textContent.includes("+ Ready-made chart or table")`);
    await press(".card-form", "Cancel");
    await see(`${LAST} .more`);
    await press(LAST, "Delete");
    await has(LAST, "Delete this card?");
    await press(LAST, "Delete");
    await press(".views", "Delete this view");
    await until(browser, `![...document.querySelectorAll(".views .bar h2")].some((one) => one.textContent.startsWith("Made"))`);
  });

  test(`${name}: what another editor changes shows without a click`, async () => {
    // Not where the files are on another system.
    if (!served.change) return;
    await open();
    await has(`${card(1)} h3`, "Sold");
    served.change("views/week.toml", (text) => text.replace(`title = "Sold"`, `title = "Sold so far"`));
    await has(`${card(1)} h3`, "Sold so far");
    served.change("views/week.toml", (text) => `${text}\n[[card]\n`);
    await has(".views", "Correct it in views/week.toml");
    served.change("views/week.toml", (text) => text.replace("\n[[card]\n", "").replace("Sold so far", "Sold"));
    await has(`${card(1)} h3`, "Sold");
    // A chart follows the data.
    served.change("sales.csv", (text) => text.replace("2026-11-28,28", "2026-11-28,128"));
    await has(`${card(1)} .large`, "506");
    await has(`${card(1)} .part-now`, " 128");
    served.change("sales.csv", (text) => text.replace("2026-11-28,128", "2026-11-28,28"));
    await has(`${card(1)} .large`, "406");
  });

  test(`${name}: nothing goes wrong when somebody else changes the files at the same time`, async () => {
    if (!served.folder) return;
    const file = (name: string) => join(served.folder!, "views", name);
    const names = ["april.toml", "m.toml"];
    const card = (title: string, more = 'text = "a"') => `\n[[card]]\ntitle = "${title}"\n${more}\n`;
    try {
      const chart = 'across = "day"\ndraw = [\n  { line = "High", from = "daily" },\n]';
      const wrong = 'across = "day"\ndraw = [{ line = "cupps", from = "daily" }]';
      writeFileSync(file("m.toml"), card("One") + card("Two", chart) + card("Three", 'table = "part"') + card("Four", wrong));
      const VIEWS = '.views .part-list[aria-label="View"]';
      const options = ".part-lines [role=option]";
      const list = async () => {
        await until(browser, `document.querySelector('${VIEWS}')`);
        await click(browser, VIEWS);
        await until(browser, `document.querySelector("${options}")`);
        const count = await browser.js<number>(`document.querySelectorAll("${options}").length`);
        await browser.key("Escape");
        return count;
      };
      const counts = async (many: number) => {
        for (let tries = 0; (await list()) !== many; tries += 1) assert(tries < 50, `never ${many} views`);
      };
      await open();
      await counts(2);
      await open();
      const pick = (value: string) => pickFrom(browser, VIEWS, value);
      // The first one of the list is open. One that comes before it does not take its place.
      await has(`${LAST} h3`, "Four");
      await has(card3, "part runs inside other steps and has no result of its own.");
      await has(LAST, "Line 20: daily has no column cupps.");
      await see(`${card1} .more`);
      await press(card1, "Delete");
      await has(card1, "Delete this card?");
      writeFileSync(file("april.toml"), card("April"));
      await counts(3);
      await has(card1, "Delete this card?");
      // Another card at the same place is another question.
      const text = readFileSync(file("m.toml"), "utf8");
      writeFileSync(file("m.toml"), card("New") + text);
      await has(`${card1} h3`, "New");
      assert.doesNotMatch(await text1(), /Delete/);
      await has(LAST, "Line 24: daily has no column cupps.");
      await see(`${card1} .more`);
      await press(card1, "Delete");
      await pick("april");
      await has(`${card1} h3`, "April");
      assert.doesNotMatch(await text1(), /Delete/);
      await pick("m");

      // A column in other letters is the same one, and stays as it was written.
      await see(`${card3} .more`);
      await press(card3, "Change");
      await until(browser, `document.querySelector('.card-form .part-list[aria-label="Column"]')`);
      await until(browser, `document.querySelector(".two .view-card path.part-line")`);
      await until(browser, `document.activeElement?.matches(".card-form .text input")`);
      await browser.key("End");
      await type("!");
      await press(".card-form", "Save card");
      await until(browser, `!document.querySelector(".card-form")`);
      await has(`${card3} h3`, "Two!");
      assert.equal(readFileSync(file("m.toml"), "utf8"), (card("New") + text).replace("Two", "Two!"));
    } finally {
      for (const name of names) rmSync(file(name), { force: true });
    }
  });
}
