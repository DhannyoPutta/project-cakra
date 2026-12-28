// Measures how fast charts answer the pointer, and that they do nothing without one. It is a part
// of `npm run speed`, and not one of the tests, because the answer depends on what else the
// computer does.
//
// Targets, set before the first measurement: with 20,000 points, waking takes less than 16 ms, and
// 95 of 100 frames while the pointer moves are under 20 ms. Twenty charts have nothing to do while
// the pointer is outside of them.

import { browsers, nap } from "./browser.ts";
import { frames, said } from "./frames.ts";
import { serve } from "./page.ts";

const server = await serve();
const STEPS = 180;

for (const { name, start } of browsers) {
  const browser = await start();
  await browser.open(`${server.address}charts.html`, 1440, 900);
  await nap(1500);
  // Counts what the charts do: how long each of their frames works, and what changes in them.
  await browser.js(`(() => {
    const ask = window.requestAnimationFrame.bind(window);
    window.worked_ = [];
    window.requestAnimationFrame = (work) => ask((now) => {
      const from = performance.now();
      work(now);
      if (!window.isFrames_) window.worked_.push(performance.now() - from);
    });
    window.changed_ = 0;
    new MutationObserver((all) => { window.changed_ += all.length; })
      .observe(document.querySelector("#charts main"), { subtree: true, childList: true, attributes: true, characterData: true });
  })()`);
  const done = () => browser.js<{ worked: number[]; changed: number }>(
    `(({ worked_: worked, changed_: changed }) => (window.worked_ = [], window.changed_ = 0, { worked, changed }))(window)`,
  );
  const box = await browser.js<{ x: number; y: number; width: number; height: number }>(
    `(({ x, y, width, height }) => ({ x, y, width, height }))(document.querySelector(".part-answers").getBoundingClientRect())`,
  );
  // On the edge of the page, beside all charts.
  for (let i = 0; i < 60; i += 1) await browser.mouse("move", 4 + (i % 6), 100 + i * 8);
  await nap(300);
  const { worked, changed } = await done();
  console.log(`${name}, pointer outside of 20 charts: ${worked.length} frames of work, ${changed} changes`);

  const waking: number[] = [];
  for (let i = 0; i < 10; i += 1) {
    await browser.mouse("move", box.x + box.width / 2 + i * 3, box.y + box.height / 2);
    await nap(120);
    waking.push((await done()).worked[0] ?? Number.NaN);
    await browser.mouse("move", 5, 5);
    await nap(120);
    await done();
  }
  waking.sort((a, b) => a - b);
  console.log(`${name}, waking 20,000 points ten times: half ${waking[5]!.toFixed(1)} ms, slowest ${waking[9]!.toFixed(1)} ms`);

  await browser.js("(window.isFrames_ = true, 1)");
  const wave = (i: number) => ({
    x: box.x + box.width * (0.5 + 0.4 * Math.sin(i / 15)), y: box.y + box.height * (0.5 + 0.4 * Math.sin(i / 7)),
  });
  const moved = await frames(browser, STEPS, (i) => browser.mouse("move", wave(i).x, wave(i).y));
  console.log(`${name}, moving over 20,000 points: ${said(moved)}`);
  await browser.close();
}
await server.close();
