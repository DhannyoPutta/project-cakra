// What a user does on the page, for the tests in real browsers.

import assert from "node:assert/strict";
import { nap, type Browser } from "./browser.ts";

/** Asks the page until it says yes. */
export async function until(browser: Browser, code: string, what = code) {
  for (let tries = 0; !(await browser.js(`Boolean(${code})`)); tries += 1) {
    assert(tries < 100, `never: ${what}`);
    await nap(50);
  }
}

/** While `window.isRefusing`, the board says no with these words to what the page sends to a path
 * like this. Only its own server has the proof, so the answer takes that from a real one. */
export const refusing = (browser: Browser, path: string, message: string) =>
  browser.js(`(() => {
    const real = window.fetch;
    window.fetch = async (path, options) => {
      if (!window.isRefusing || options?.method !== "POST" || !new RegExp(${JSON.stringify(path)}).test(path)) return real(path, options);
      const { headers } = await real("/api/nothing", { headers: options.headers });
      return new Response(JSON.stringify({ error: "trouble", message: ${JSON.stringify(message)} }), { status: 409, headers });
    };
    window.isRefusing = true;
    return 1;
  })()`);

export const text = (browser: Browser, where: string) =>
  browser.js<string>(`document.querySelector(${JSON.stringify(where)})?.textContent ?? ""`);

export async function click(browser: Browser, where: string) {
  await browser.js(`((one) => {
    const { top, bottom } = one.getBoundingClientRect();
    if (top < 0 || bottom > innerHeight) one.scrollIntoView({ block: "center" });
    return 1;
  })(document.querySelector(${JSON.stringify(where)}))`);
  const measure = () => browser.js<{ x: number; y: number }>(
    `(({ x, y, width }) => ({ x: x + width / 2, y: y + 12 }))(
      document.querySelector(${JSON.stringify(where)}).getBoundingClientRect())`,
  );
  // A row that just became narrower wraps one moment later, and what is in it moves.
  let place = await measure();
  for (let tries = 0; tries < 20; tries += 1) {
    await nap(40);
    const before = place;
    place = await measure();
    if (place.x === before.x && place.y === before.y) break;
  }
  const { x, y } = place;
  await browser.mouse("move", x, y);
  await browser.mouse("down", x, y);
  await browser.mouse("up", x, y);
}

/** Until the cards of the project that shows are where they stay. */
export async function still(browser: Browser) {
  const places = `[...document.querySelectorAll(".project:not([hidden]) [data-card]")].map((card) => {
    const { x, y } = card.getBoundingClientRect();
    return [x, y].join();
  }).join(" ")`;
  for (let [before, now] = ["", " "]; before !== now; ) {
    before = now;
    await nap(150);
    now = await browser.js<string>(places);
  }
}

/** Chooses from a list of the library, with real clicks. */
export async function choose(browser: Browser, list: string, value: string) {
  await browser.js(`(document.querySelector(${JSON.stringify(list)}).scrollIntoView({ block: "center" }), 1)`);
  await click(browser, list);
  const line = `.part-lines [data-value=${JSON.stringify(value)}]`;
  await until(browser, `document.querySelector(${JSON.stringify(line)})`, `${value} in ${list}`);
  await click(browser, line);
  await until(browser, `document.querySelector(${JSON.stringify(list)})?.dataset.value === ${JSON.stringify(value)}`, `${value} chosen in ${list}`);
}

/** The same by what the line says, where the value of it is of no interest. */
export async function chooseWords(browser: Browser, list: string, words: string) {
  await click(browser, list);
  const line = `[...document.querySelectorAll(".part-lines [role=option]")].find((one) => one.textContent === ${JSON.stringify(words)})`;
  await until(browser, line, `${words} in ${list}`);
  const id = await browser.js<string>(`${line}.id`);
  await click(browser, `[id="${id}"]`);
}

export const tab = (name: string) => `[role="tab"][id$="${name}"]`;

/** Goes to one value of a chart with the arrow keys, counted from 1, and the box beside it says this. */
export async function goTo(browser: Browser, chart: string, value: number, words: string) {
  await browser.js(`(document.querySelector(${JSON.stringify(chart)}).focus(), 1)`);
  for (let i = 0; i < value; i += 1) await browser.key("ArrowRight");
  const said = `document.querySelector(${JSON.stringify(`${chart} .part-tip`)})?.textContent`;
  await until(browser, `${said} === ${JSON.stringify(words)}`, `${words} in ${await browser.js(said)}`);
  await browser.js("(document.activeElement.blur(), 1)");
}
