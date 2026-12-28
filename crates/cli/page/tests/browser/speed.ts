// Measures how evenly the canvas moves with 200 cards, without and with values that can be
// changed on them, all open: `npm run speed`. Not one of the
// tests, because the answer depends on what else the computer does.
//
// Target, set before the first measurement: 95 of 100 frames under 20 ms, none over 50 ms.

import { browsers, nap } from "./browser.ts";
import { serve } from "./page.ts";

const server = await serve();
const STEPS = 180;

for (const { name, start } of browsers) for (const more of ["", "&knobs&open"]) {
  const browser = await start();
  await browser.open(`${server.address}?cards=200${more}`, 1440, 900);
  await nap(1500);

  const measure = async (what: string, step: (i: number) => Promise<void>) => {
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
    // As fast as a mouse, and without waiting for the page.
    const asked: Promise<void>[] = [];
    for (let i = 0; i < STEPS; i += 1) {
      asked.push(step(i));
      await nap(12);
    }
    await Promise.all(asked);
    const frames = await browser.js<number[]>(
      "(cancelAnimationFrame(window.going_), window.frames_)",
    );
    frames.sort((a, b) => a - b);
    const at = (part: number) => frames[Math.floor(part * (frames.length - 1))]!.toFixed(1);
    const good = frames.filter((time) => time < 20).length / frames.length;
    console.log(
      `${name.padEnd(8)} ${what.padEnd(8)} ${String(frames.length).padStart(4)} frames, ` +
        `half ${at(0.5)} ms, 95 of 100 ${at(0.95)} ms, slowest ${at(1)} ms, ` +
        `${(100 * good).toFixed(1)}% under 20 ms`,
    );
  };

  const wave = (i: number) => Math.round(150 * Math.sin(i / 15));
  const card3d = await browser.js<string>(`(() => {
    const picture = document.createElement("canvas").getContext("webgl");
    const more = picture?.getExtension("WEBGL_debug_renderer_info");
    return more ? picture.getParameter(more.UNMASKED_RENDERER_WEBGL) : "no graphics card";
  })()`);
  console.log(`${name}${more && ", all open"}, painted by ${card3d}`);
  await measure("rest", () => Promise.resolve());
  const card = await browser.js<{ x: number; y: number }>(`(({ x, y, width }) =>
    ({ x: x + width / 2, y: y + 6 }))(
    document.querySelectorAll("[data-card]")[104].getBoundingClientRect())`);
  await browser.mouse("down", card.x, card.y);
  await measure("drag", (i) => browser.mouse("move", card.x + wave(i), card.y + i / 2));
  await browser.mouse("up", card.x, card.y);
  await measure("move", (i) => browser.wheel(700, 400, { x: Math.round(wave(i) / 10), y: 7 - (i % 15) }));
  await measure("zoom", (i) =>
    browser.wheel(700, 400, { y: i % 60 < 30 ? -4 : 4, ctrl: true }));
  await browser.close();
}
await server.close();
