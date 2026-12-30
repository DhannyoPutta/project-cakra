// What the page of today shows for the view: every word with its place, every line and bar, and what
// the box beside the pointer says at each place. Goes into `page.json`, and a picture beside it.

import { spawn } from "node:child_process";
import { writeFileSync } from "node:fs";
import process from "node:process";
import { browsers, nap } from "./tests/browser/browser.ts";
import { click, until } from "./tests/browser/hands.ts";

const [, , project, out] = process.argv as [string, string, string, string];
const board = spawn(process.env.CAKRAWALA!, ["board", "--no-open", project], { stdio: ["ignore", "pipe", "inherit"] });
const address = await new Promise<string>((done) => {
  let all = "";
  board.stdout.on("data", (some) => {
    all += some;
    const found = /The board is at (\S+)/.exec(all);
    if (found) done(found[1]!);
  });
});
const { origin, hash } = new URL(address);
const headers = { "Cakrawala-Key": new URLSearchParams(hash.slice(1)).get("key")!, "Content-Type": "application/json" };
const ask = async (path: string, body?: object) =>
  (await fetch(`${origin}/api/at/1${path}`, { headers, ...(body && { method: "POST", body: JSON.stringify(body) }) })).json() as Promise<any>;
let state = await ask("/state");
const isDone = () => state.steps.every((step: any) => ["data", "up_to_date"].includes(step.standing.is));
if (state.question) await ask("/allow", { id: state.question.id });
if (!isDone()) await ask("/run", {});
for (let i = 0; i < 200 && !isDone(); i += 1) {
  await nap(500);
  state = await ask("/state");
}
console.log(state.steps.map((step: any) => `${step.name} ${step.standing.is}`).join(", "));
const browser = await browsers[0]!.start();
await browser.open(address, 1440, 1700);
await until(browser, `document.querySelector("[data-card]")`);
const tab = `[...document.querySelectorAll('[role="tab"]')].find((one) => one.textContent === "Views")`;
await until(browser, tab);
await browser.js(`(${tab}.id = "views-tab", 1)`);
await click(browser, "#views-tab");
await until(browser, `document.querySelectorAll(".view-card svg text").length > 6 && document.querySelector(".few td")`);
await nap(500);
const seen = await browser.js(`(() => {
  const root = document.querySelector(".views .cards").getBoundingClientRect();
  const place = ({ x, y, width, height }) => [x - root.x, y - root.y, width, height].map((one) => Math.round(one * 10) / 10);
  return {
    title: document.querySelector(".views .bar h2").textContent,
    place: [root.x, root.y, root.width, root.height],
    cards: [...document.querySelectorAll(".view-card")].map((card) => {
      const walk = document.createTreeWalker(card, NodeFilter.SHOW_TEXT);
      const words = [];
      for (let node = walk.nextNode(); node; node = walk.nextNode()) {
        // The page hides the kinds of the columns on a card.
        if (!node.textContent.trim() || node.parentElement.checkVisibility() === false) continue;
        const range = document.createRange();
        range.selectNodeContents(node);
        words.push({ words: node.textContent.trim(), at: place(range.getBoundingClientRect()) });
      }
      const chart = card.querySelector(".part-answers");
      return {
        at: place(card.getBoundingClientRect()), words,
        chart: chart && place(chart.getBoundingClientRect()),
        paths: [...card.querySelectorAll(".part-answers path")].map((one) => ({ is: one.getAttribute("class").slice(5), d: one.getAttribute("d"), colour: getComputedStyle(one)[one.getAttribute("class") === "part-bars" ? "fill" : "stroke"] })),
        across: [...card.querySelectorAll(".part-across")].map((one) => Math.round(Number(one.getAttribute("y1")) * 10) / 10),
      };
    }),
  };
})()`) as any;
await browser.picture(`${out}\\page.png`);
for (let i = 0; i < seen.cards.length; i += 1) {
  await browser.js(`(document.querySelectorAll(".view-card")[${i}].querySelector(".part-answers").focus(), 1)`);
  const tips: string[] = [];
  for (;;) {
    await browser.key("ArrowRight");
    await nap(30);
    const told = await browser.js<string>(`document.activeElement.getAttribute("aria-valuetext")`);
    if (told === tips.at(-1) || tips.length > 200) break;
    tips.push(told);
  }
  seen.cards[i].tips = tips;
}
writeFileSync(`${out}\\page.json`, JSON.stringify(seen, null, 1));
await browser.close();
board.kill();
