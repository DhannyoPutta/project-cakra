// The controls of the library, on the page `try/parts.html`.

import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { browsers, nap, type Browser } from "./browser.ts";
import { choose, click, text, until } from "./hands.ts";
import { serve } from "./page.ts";

for (const { name, start } of browsers) {
  let browser: Browser;
  let page: Awaited<ReturnType<typeof serve>>;
  before(async () => {
    page = await serve();
    browser = await start();
  });
  after(async () => {
    await browser.close();
    await page.close();
  });

  const open = async () => {
    await browser.open("about:blank", 1100, 900);
    await browser.open(`${page.address}parts.html`, 1100, 900);
    await until(browser, `document.querySelector(".part-list")`);
  };
  const list = (words: string) => `.part-list[aria-label="${words}"]`;
  const field = (words: string) => `input[aria-label="${words}"]`;
  const pressed = () => browser.js<string[]>("pressed");
  const type = async (words: string) => {
    for (const letter of words) await browser.key(letter);
  };
  const line = () => text(browser, ".part-lines [data-at]");

  test(`${name}: buttons say that they were pressed, and those that are off do nothing`, async () => {
    await open();
    const buttons = await browser.js<number>(`document.querySelectorAll("[aria-label=Buttons] .part-button").length`);
    for (let i = 0; i < buttons; i += 1) {
      await browser.js(`(document.querySelectorAll("[aria-label=Buttons] .part-button").forEach((one, i) => one.id = "b" + i), 1)`);
      await click(browser, `#b${i}`);
    }
    assert.deepEqual(await pressed(), ["main", "plain", "text", "sign", "low"]);
    // One can still get there with the keyboard and hear what it is.
    assert.equal(await browser.js(`(document.querySelector("#b1").focus(), document.activeElement.id)`), "b1");
    await browser.key("Enter");
    assert.equal((await pressed()).length, 5);
  });

  test(`${name}: there are two heights, and buttons and fields share them`, async () => {
    await open();
    const heights = await browser.js<number[]>(
      `[...new Set([...document.querySelectorAll(".part-button, .part-list, .part-box:not([data-long]), .part-one-of")].map((one) => one.offsetHeight))].sort()`,
    );
    assert.deepEqual(heights, [24, 30]);
  });

  test(`${name}: a list works with the pointer`, async () => {
    await open();
    await choose(browser, list("City"), "Rome");
    assert.match(await text(browser, "#chosen"), /"city":"Rome"/);
    assert.equal(await browser.js(`document.querySelector(".part-lines")`), null);
    // A click elsewhere closes it and chooses nothing.
    await click(browser, list("City"));
    await until(browser, `document.querySelector(".part-lines")`);
    await click(browser, field("Name"));
    await until(browser, `!document.querySelector(".part-lines")`);
    assert.match(await text(browser, "#chosen"), /"city":"Rome"/);
    await click(browser, list("Off list"));
    await nap(100);
    assert.equal(await browser.js(`document.querySelector(".part-lines")`), null);
  });

  test(`${name}: a list works with the keyboard`, async () => {
    await open();
    await browser.js(`(document.querySelector('${list("City")}').focus(), 1)`);
    await browser.key("ArrowDown");
    assert.equal(await line(), "Milan");
    await browser.key("ArrowDown");
    await browser.key("ArrowDown");
    assert.equal(await line(), "Osaka");
    // A screen reader hears the line that is chosen now.
    assert.equal(await browser.js(`document.getElementById(document.activeElement.getAttribute("aria-activedescendant")).textContent`), "Osaka");
    await browser.key("Enter");
    assert.match(await text(browser, "#chosen"), /"city":"Osaka"/);
    // Escape closes only the list, and what it stands in never hears it.
    await browser.key("Enter");
    await browser.key("End");
    await browser.key("Escape");
    assert.equal(await browser.js(`document.querySelector(".part-lines")`), null);
    assert.match(await text(browser, "#chosen"), /"city":"Osaka"/);
    assert.deepEqual(await pressed(), []);
    await browser.key("Escape");
    assert.deepEqual(await pressed(), ["escape"]);
    // Letters go to the line that begins with them.
    await type("ro");
    assert.match(await text(browser, "#chosen"), /"city":"Rome"/);
  });

  test(`${name}: a long list shows the line that is chosen, and stays within the window`, async () => {
    await open();
    await browser.js(`(document.querySelector('${list("Many")}').focus(), 1)`);
    await browser.key("Enter");
    await browser.key("End");
    const { bottom, lineBottom, height } = await browser.js<{ bottom: number; lineBottom: number; height: number }>(`(() => {
      const list = document.querySelector(".part-lines").getBoundingClientRect();
      const line = document.querySelector(".part-lines [data-at]").getBoundingClientRect();
      return { bottom: list.bottom, lineBottom: line.bottom, height: innerHeight };
    })()`);
    assert.equal(await line(), "column_60");
    assert(lineBottom <= bottom && bottom <= height, `${lineBottom} ${bottom} ${height}`);
  });

  test(`${name}: the wheel at the end of a long list does not move the page`, async () => {
    await open();
    await browser.js(`(document.querySelector('${list("Many")}').focus(), 1)`);
    await browser.key("Enter");
    await browser.key("End");
    const { x, y, isLonger } = await browser.js<{ x: number; y: number; isLonger: boolean }>(`(({ x, y }) => ({
      x: x + 20, y: y + 40, isLonger: document.documentElement.scrollHeight > innerHeight,
    }))(document.querySelector(".part-lines").getBoundingClientRect())`);
    assert(isLonger);
    const before = await browser.js("scrollY");
    await browser.mouse("move", x, y);
    for (let i = 0; i < 3; i += 1) {
      await browser.wheel(x, y, { y: 300 });
      await nap(100);
    }
    assert.equal(await browser.js("scrollY"), before);
    assert.equal(await browser.js(`document.querySelector(".part-lines") !== null`), true);
  });

  test(`${name}: what is typed arrives, and a number stays between its ends`, async () => {
    await open();
    await click(browser, field("Name"));
    await type("visits");
    assert.match(await text(browser, "#typed"), /"text":"visits"/);
    const days = "input[type=number]";
    assert.equal(await browser.js(`document.querySelector("${days}").labels[0].textContent`), "Days");
    await click(browser, `[aria-label="More: Days"]`);
    assert.match(await text(browser, "#typed"), /"days":15/);
    await browser.js(`(document.querySelector("${days}").focus(), document.querySelector("${days}").select(), 1)`);
    await browser.key("Backspace");
    // Empty is no number yet, and the last one stays.
    assert.match(await text(browser, "#typed"), /"days":15/);
    await type("99");
    assert.match(await text(browser, "#typed"), /"days":20/);
    await click(browser, field("Name"));
    assert.equal(await browser.js(`document.querySelector("${days}").value`), "20");
    assert.equal(await browser.js(`document.querySelector('[aria-label="More: Days"]').ariaDisabled`), "true");
  });

  test(`${name}: a menu works with the keys, stays in its area, and gives the keyboard back`, async () => {
    await open();
    const more = `[aria-label="Menu"] [aria-label="More"]`;
    const here = () => browser.js<string>("document.activeElement.ariaLabel ?? document.activeElement.textContent");
    const isGone = () => browser.js<boolean>(`document.querySelector(".part-menu") === null`);
    const isHere = () => until(browser, `document.querySelector(".part-menu")`);
    await click(browser, more);
    await isHere();
    assert.equal(await browser.js(`(() => {
      const [menu, area] = [".part-menu", ".area"].map((one) => document.querySelector(one).getBoundingClientRect());
      return menu.left >= area.left && menu.right <= area.right && menu.top >= area.top && menu.bottom <= area.bottom;
    })()`), true);
    assert.equal(await here(), "Change");
    await browser.key("ArrowUp");
    assert.equal(await here(), "Change");
    for (let i = 0; i < 2; i += 1) await browser.key("ArrowDown");
    // One that is off says so and does nothing.
    assert.equal(await here(), "Paste");
    await browser.key("Enter");
    assert.deepEqual([await pressed(), await isGone()], [[], false]);
    await browser.key("ArrowDown");
    await browser.key("Enter");
    assert.deepEqual([await pressed(), await isGone(), await here()], [["delete"], true, "More"]);
    // Escape closes only the menu, and what it stands in never hears it.
    await browser.key("Enter");
    await isHere();
    await browser.key("Escape");
    assert.deepEqual([await pressed(), await isGone(), await here()], [["delete"], true, "More"]);
    // With the pointer: a line, the button again, and somewhere else.
    await click(browser, more);
    await isHere();
    await click(browser, ".part-menu > :nth-child(2)");
    assert.deepEqual([await pressed(), await isGone()], [["delete", "copy"], true]);
    await click(browser, more);
    await isHere();
    await click(browser, more);
    assert.equal(await isGone(), true);
    await click(browser, more);
    await isHere();
    await click(browser, field("Name"));
    assert.deepEqual([await isGone(), await here()], [true, "Name"]);
  });

  test(`${name}: one of a few, a tick and a switch work with the keyboard and the pointer`, async () => {
    await open();
    const chosen = async () => JSON.parse(await text(browser, "#chosen"));
    await browser.js(`(document.querySelector("[aria-label=Period] input:checked").focus(), 1)`);
    await browser.key("ArrowRight");
    assert.equal((await chosen()).period, "month");
    await click(browser, "[aria-label=Period] label:first-child");
    assert.equal((await chosen()).period, "day");
    await browser.js(`(document.querySelectorAll(".part-tick input").forEach((one, i) => one.id = "t" + i), 1)`);
    assert.equal(await browser.js(`document.querySelector("#t1").indeterminate`), true);
    await click(browser, "#t0");
    await browser.js(`(document.querySelector("#t3").focus(), 1)`);
    await browser.key(" ");
    assert.deepEqual([(await chosen()).isTicked, (await chosen()).isOn], [true, false]);
    assert.equal(await browser.js(`document.querySelector("#t3").role`), "switch");
  });

  test(`${name}: a calendar takes a first and a last day`, async () => {
    await open();
    const day = (words: string) => `.part-days [aria-label="${words}"]`;
    const span = async () => (({ from, to }) => [from, to])(JSON.parse(await text(browser, "#chosen")));
    const here = () => browser.js<string>("document.activeElement.ariaLabel");
    assert.equal(await text(browser, ".part-month"), "January 2027");
    assert.equal(await browser.js(`document.querySelectorAll(".part-weeks [data-between]").length`), 3);
    await click(browser, day("20 January 2027"));
    await click(browser, day("22 January 2027"));
    assert.deepEqual(await span(), ["2027-01-20", "2027-01-22"]);
    // The other end stays, also if the next one is before the first.
    await click(browser, day("19 January 2027"));
    assert.deepEqual(await span(), ["2027-01-19", "2027-01-22"]);
    await click(browser, day("18 January 2027"));
    assert.deepEqual(await span(), ["2027-01-18", "2027-01-22"]);
    await browser.js(`(document.querySelector('${day("18 January 2027")}').focus(), 1)`);
    for (const key of ["ArrowDown", "ArrowDown", "ArrowRight"]) await browser.key(key);
    assert.equal(await here(), "2 February 2027");
    assert.equal(await text(browser, ".part-month"), "February 2027");
    await browser.key("Enter");
    assert.deepEqual(await span(), ["2027-01-18", "2027-02-02"]);
    // Only one of the days is in the way of whoever goes on with Tab.
    assert.equal(await browser.js(`document.querySelectorAll(".part-weeks [tabindex='0']").length`), 1);
  });

  test(`${name}: a list can add something, and a line that only says something is not chosen`, async () => {
    await open();
    await click(browser, list("Add an input"));
    await until(browser, `document.querySelector(".part-lines")`);
    await browser.key("End");
    await browser.key("Enter");
    assert.deepEqual(await pressed(), []);
    await browser.key("ArrowUp");
    await browser.key("Enter");
    assert.deepEqual(await pressed(), ["added"]);
  });

  test(`${name}: the arrow keys go through the tabs, and round`, async () => {
    await open();
    const on = () => text(browser, `[role=tab][aria-selected="true"]`);
    await click(browser, "#Setup");
    await browser.key("ArrowRight");
    assert.equal(await on(), "Views");
    await browser.key("ArrowRight");
    assert.deepEqual([await on(), await browser.js("document.activeElement.id")], ["Result", "Result"]);
    assert.equal(await browser.js(`document.querySelector(".part-bar").offsetHeight`), 38);
  });

  test(`${name}: a question takes the keyboard, no Enter answers it, and Escape leaves it`, async () => {
    await open();
    const button = `[aria-label="Question"] .part-button`;
    await click(browser, button);
    await until(browser, `document.activeElement?.matches(".part-question")`);
    await browser.key("Enter");
    assert.deepEqual(await pressed(), []);
    await browser.key("Escape");
    assert.equal(await browser.js(`document.querySelector(".part-question")`), null);
    assert.equal(await browser.js(`document.activeElement.textContent`), "Read all");
  });

  test(`${name}: a mistake belongs to its field for a screen reader too`, async () => {
    await open();
    assert.equal(
      await browser.js(`(() => {
        const wrong = document.querySelector("[aria-invalid=true]");
        return document.getElementById(wrong.getAttribute("aria-describedby")).textContent;
      })()`),
      "This must be a number.",
    );
  });
}
