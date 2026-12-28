// How evenly a page moves while somebody uses it.

import { nap, type Browser } from "./browser.ts";

/** Between two steps, in milliseconds: as fast as a mouse. */
const STEP = 12;

/** Does the steps without waiting for the page, and says how long each frame took, from the
 *  shortest to the longest. */
export async function frames(browser: Browser, steps: number, step: (i: number) => Promise<void>) {
  await browser.js(`(() => {
    window.frames_ = [];
    let last;
    const next = (now) => {
      if (last !== undefined) window.frames_.push(now - last);
      last = now;
      window.going_ = requestAnimationFrame(next);
    };
    window.going_ = requestAnimationFrame(next);
  })()`);
  const asked: Promise<void>[] = [];
  for (let i = 0; i < steps; i += 1) {
    asked.push(step(i));
    await nap(STEP);
  }
  await Promise.all(asked);
  const all = await browser.js<number[]>("(cancelAnimationFrame(window.going_), window.frames_)");
  return all.sort((a, b) => a - b);
}

export function said(frames: number[]) {
  const at = (part: number) => frames[Math.floor(part * (frames.length - 1))]!.toFixed(1);
  const good = frames.filter((time) => time < 20).length / frames.length;
  return `${String(frames.length).padStart(4)} frames, half ${at(0.5)} ms, 95 of 100 ${at(0.95)} ms, ` +
    `slowest ${at(1)} ms, ${(100 * good).toFixed(1)}% under 20 ms`;
}
