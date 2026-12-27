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

export const text = (browser: Browser, where: string) =>
  browser.js<string>(`document.querySelector(${JSON.stringify(where)})?.textContent ?? ""`);

export async function click(browser: Browser, where: string) {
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

export const tab = (name: string) => `[role="tab"][id$="${name}"]`;
