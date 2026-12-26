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
  const { x, y } = await browser.js<{ x: number; y: number }>(
    `(({ x, y, width }) => ({ x: x + width / 2, y: y + 12 }))(
      document.querySelector(${JSON.stringify(where)}).getBoundingClientRect())`,
  );
  await browser.mouse("move", x, y);
  await browser.mouse("down", x, y);
  await browser.mouse("up", x, y);
}

export const tab = (name: string) => `[role="tab"][id$="${name}"]`;
