// Measures how evenly the canvas moves with 200 cards, without and with values that can be
// changed on them, all open, and with a chart on every third: `npm run speed`. Not one of the
// tests, because the answer depends on what else the computer does.
//
// Target, set before the first measurement: 95 of 100 frames under 20 ms, none over 50 ms.

import { browsers, nap } from "./browser.ts";
import { frames, said } from "./frames.ts";
import { serve } from "./page.ts";

const server = await serve();
const STEPS = 180;

for (const { name, start } of browsers) for (const more of ["", "&knobs&open", "&charts"]) {
  const browser = await start();
  await browser.open(`${server.address}?cards=200${more}`, 1440, 900);
  await nap(1500);

  const measure = async (what: string, step: (i: number) => Promise<void>) => {
    console.log(`${name.padEnd(8)} ${what.padEnd(8)} ${said(await frames(browser, STEPS, step))}`);
  };

  const wave = (i: number) => Math.round(150 * Math.sin(i / 15));
  const card3d = await browser.js<string>(`(() => {
    const picture = document.createElement("canvas").getContext("webgl");
    const more = picture?.getExtension("WEBGL_debug_renderer_info");
    return more ? picture.getParameter(more.UNMASKED_RENDERER_WEBGL) : "no graphics card";
  })()`);
  console.log(`${name}${{ "": "", "&knobs&open": ", all open", "&charts": ", every third a chart" }[more]}, painted by ${card3d}`);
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
  // Past half of the real size and back, where cards become simple or whole as soon as the zoom rests.
  const zoom = "new DOMMatrix(getComputedStyle(document.querySelector('.world')).transform).a";
  while ((await browser.js<number>(zoom)) < 0.55) await browser.wheel(700, 400, { y: -4, ctrl: true });
  await nap(500);
  await measure("half", (i) =>
    browser.wheel(700, 400, { y: i % 60 < 30 ? 1 : -1, ctrl: true }));
  await browser.close();
}
await server.close();
