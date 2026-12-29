// Every ready-made part, with a real pointer on it. What the box says is compared with answers
// that are worked out by hand.

import assert from "node:assert/strict";
import { writeFileSync } from "node:fs";
import { join } from "node:path";
import { after, before, test } from "node:test";
import { browsers, nap, type Browser } from "./browser.ts";
import { EXAMPLES, HOSTILE, IMAGES } from "./gallery.ts";
import { click, tab, text, until } from "./hands.ts";
import { putBack, serveProject, type Served } from "./project.ts";

for (const { name, start } of browsers) {
  let browser: Browser;
  let served: Served;
  before(async () => {
    served = await serveProject("CHARTS", true);
    await putBack(served.address);
    browser = await start();
    await browser.open(served.address, 1500, 1500);
    await until(browser, `document.querySelector("[data-card]")`);
    await click(browser, tab("Views"));
    await until(browser, `document.querySelectorAll(".views .view-card").length === ${EXAMPLES.length}`);
    // What comes later moves the cards below it.
    await until(browser, `!document.querySelector(".views .no-chart")`);
  });
  after(async () => {
    await browser.close();
    served.close();
  });

  EXAMPLES.forEach(({ title, about, now, legend, says, table, points = [] }, i) => {
    test(`${name}: ${title} says what is under the pointer`, async () => {
      const card = `.views .view-card:nth-child(${i + 1})`;
      // A table has its cells instead of a picture, and texts and images are what they are.
      const chart = `${card} :is(.part-answers, .part-scroll)`;
      if (says !== undefined) {
        await until(browser, `document.querySelector("${card} .part-large")`, `${title}: ${await text(browser, card)}`);
        assert.equal(await browser.js(`document.querySelector("${card} .part-figure").textContent`), says);
        if (points.length === 0) return;
      }
      await until(browser, `document.querySelector("${chart}")`, `${title}: ${await text(browser, card)}`);
      if (about !== undefined) assert.equal(await text(browser, `${card} .part-about`), about);
      if (legend !== undefined) assert.equal(await text(browser, `${card} .part-legend`), legend);
      if (now !== undefined) assert.equal(await text(browser, `${card} .part-now`), now);
      if (table !== undefined) {
        const cells = `[...document.querySelectorAll("${card} .part-table tr")].map(({ children }) => [...children].map(({ textContent }) => textContent).join("|")).join("\\n")`;
        assert.equal(await browser.js(cells), table);
        if (points.length === 0) return;
      }
      await browser.js(`(document.querySelector("${chart}").scrollIntoView({ block: "center" }), 1)`);
      await nap(150);
      const box = await browser.js<{ x: number; y: number; width: number; height: number }>(
        `(({ x, y, width, height }) => ({ x, y, width, height }))(document.querySelector("${chart}").getBoundingClientRect())`,
      );
      for (const [across, down, told] of points) {
        await browser.mouse("move", box.x + box.width * across, box.y + box.height * down);
        const tip = `document.querySelector("${card} .part-tip")?.textContent`;
        await until(browser, `${tip} === ${JSON.stringify(told)}`, `${told} in ${await browser.js(tip)}`);
      }
      // Without a pointer, it is only a picture again.
      await browser.mouse("move", 5, 5);
      await until(browser, `!document.querySelector(".part-tip, .part-over")`);
      // The same words with the keyboard, also for a screen reader.
      await browser.js(`(document.querySelector("${chart}").focus(), 1)`);
      await browser.key("ArrowRight");
      await until(browser, `document.querySelector("${card} .part-tip")`);
      assert(await browser.js(`document.querySelector("${chart}").ariaValueText || document.querySelector("${card} [role=status]").textContent`));
      await browser.js("(document.activeElement.blur(), 1)");
      assert.equal(await browser.js("window.isHtml"), undefined);
    });
  });

  test(`${name}: no words of a chart cover each other or stick out`, async () => {
    const found = await browser.js<string>(`[...document.querySelectorAll(".views .view-card")].flatMap((card) => {
      const chart = card.querySelector(".part-answers")?.getBoundingClientRect();
      const all = [...card.querySelectorAll(".part-answers text")].map((one) => ({ words: one.textContent, box: one.getBoundingClientRect() }));
      const shared = (a, b, from, to) => Math.min(a.box[to], b.box[to]) - Math.max(a.box[from], b.box[from]);
      const wrong = all.flatMap((one, i) => [
        ...(one.box.left < chart.left - 2 || one.box.right > chart.right + 2 ? [one.words + " sticks out"] : []),
        // The boxes are higher than the letters.
        ...all.slice(i + 1).filter((other) => shared(one, other, "left", "right") > 1 && shared(one, other, "top", "bottom") > 8).map((other) => one.words + " and " + other.words),
      ]);
      return wrong.map((words) => card.querySelector(".card-title, h3, h4")?.textContent + ": " + words);
    }).join("\\n")`);
    assert.equal(found, "");
  });

  test(`${name}: only a pointer that rests asks for the row of a point`, async () => {
    const chart = `.views .view-card:nth-child(${EXAMPLES.findIndex(({ title }) => title === "What else a point has") + 1}) .part-answers`;
    await until(browser, `document.querySelector("${chart}")`);
    await browser.js(`(document.querySelector("${chart}").scrollIntoView({ block: "center" }), 1)`);
    await nap(150);
    const box = await browser.js<{ x: number; y: number; width: number; height: number }>(
      `(({ x, y, width, height }) => ({ x, y, width, height }))(document.querySelector("${chart}").getBoundingClientRect())`,
    );
    const asked = () => browser.js<number>(`performance.getEntriesByType("resource").filter(({ name }) => name.endsWith("/figure/row")).length`);
    await browser.js("(performance.clearResourceTimings(), 1)");
    for (let i = 0; i <= 40; i += 1) await browser.mouse("move", box.x + (box.width * i) / 40, box.y + box.height * (0.7 - i / 80));
    await browser.mouse("move", 5, 5);
    await nap(500);
    assert.equal(await asked(), 0);
  });

  test(`${name}: a drag looks closer, and a press keeps a box open`, async () => {
    const card = `.views .view-card:nth-child(${EXAMPLES.findIndex(({ title }) => title === "Points with a trend") + 1})`;
    const chart = `${card} .part-answers`;
    const now = `document.querySelector("${card} .part-now").textContent`;
    await browser.js(`(document.querySelector("${chart}").scrollIntoView({ block: "center" }), 1)`);
    await nap(150);
    const { x, y, width, height } = await browser.js<{ x: number; y: number; width: number; height: number }>(
      `(({ x, y, width, height }) => ({ x, y, width, height }))(document.querySelector("${chart}").getBoundingClientRect())`,
    );
    const before = await browser.js<string>(now);
    const high = `document.querySelector("${card}").getBoundingClientRect().height`;
    const highBefore = await browser.js(high);
    await browser.mouse("move", x + width * 0.4, y + height * 0.5);
    await browser.mouse("down", x + width * 0.4, y + height * 0.5);
    await browser.mouse("move", x + width * 0.6, y + height * 0.4);
    await until(browser, `document.querySelector("${card} .part-dragged") && !document.querySelector(".part-tip")`);
    // Also if the button comes up beside the chart.
    await browser.mouse("move", x + width + 30, y + height * 0.4);
    await browser.mouse("up", x + width + 30, y + height * 0.4);
    await until(browser, `/^\\d of 10 pointsShow all$/.test(${now})`, await browser.js(now));
    assert.equal(await browser.js(high), highBefore);
    await click(browser, `${card} .part-now button`);
    await until(browser, `${now} === ${JSON.stringify(before)}`);

    // The place of the one with 8 minutes.
    const tip = `document.querySelector("${card} .part-tip")`;
    await browser.mouse("move", x + width * 0.86, y + height * 0.32);
    await until(browser, tip);
    await browser.mouse("down", x + width * 0.86, y + height * 0.32);
    await browser.mouse("up", x + width * 0.86, y + height * 0.32);
    await until(browser, `${tip}?.dataset.kept`);
    const said = await browser.js<string>(`${tip}.textContent`);
    await browser.mouse("move", x + width * 0.2, y + height * 0.8);
    await nap(200);
    assert.equal(await browser.js(`${tip}.textContent`), said);
    await browser.mouse("move", 5, 5);
    await nap(100);
    await click(browser, `${card} .part-tip-close`);
    await browser.mouse("move", 5, 5);
    await until(browser, `!document.querySelector(".part-tip")`);

    // The same with the keyboard.
    await browser.js(`(document.querySelector("${chart}").focus(), 1)`);
    for (const key of ["ArrowRight", "ArrowRight", "ArrowRight", "+"]) await browser.key(key);
    await until(browser, `/of 10 points/.test(${now})`);
    await browser.key("-");
    await until(browser, `${now} === ${JSON.stringify(before)}`);
    await browser.key("ArrowRight");
    await browser.key("Enter");
    await until(browser, `${tip}?.dataset.kept`);
    await browser.key("Escape");
    await until(browser, `!document.querySelector(".part-tip")`);
    await browser.js("(document.activeElement.blur(), 1)");
  });

  const cardOf = (title: string) => `.views .view-card:nth-child(${EXAMPLES.findIndex((one) => one.title === title) + 1})`;
  /** Saves a card with a real click, and keeps the file here. */
  const saved = async (title: string, words: string, file: string) => {
    const card = cardOf(title);
    await browser.js(`(() => {
      if (window.given_) return;
      window.given_ = {};
      const real = URL.createObjectURL;
      URL.createObjectURL = (blob) => { window.blob_ = blob; return real.call(URL, blob); };
      HTMLAnchorElement.prototype.click = function () { window.given_[this.download] = window.blob_; };
    })()`);
    await browser.js(`(delete window.given_["${file}"], document.querySelector("${card} .more").scrollIntoView({ block: "center" }), 1)`);
    await click(browser, `${card} .more`);
    const line = `[...document.querySelectorAll("${card} .part-item")].find((one) => one.textContent === "${words}")`;
    await until(browser, line);
    await browser.js(`(${line}.id = "picked", 1)`);
    await click(browser, "#picked");
    await until(browser, `window.given_["${file}"]`, file);
  };
  const drawing = async (title: string, file: string) => {
    await saved(title, "Save as drawing (SVG)", file);
    return browser.js<string>(`window.given_["${file}"].text()`);
  };

  test(`${name}: a card is saved as a picture, a drawing and its numbers`, async () => {
    await saved("Stacked", "Save its numbers (CSV)", "stacked.csv");
    const numbers = await browser.js<string>(`window.given_["stacked.csv"].text()`);
    assert.deepEqual(numbers.split("\n").slice(0, 2), ["day,group,value", "2026-01-01,Coffee,6"]);

    const svg = await drawing("Stacked", "stacked.svg");
    assert(!svg.includes("var(") && !svg.includes("class="), "it needs the styles of the page");
    const seen = await browser.js<{ words: string; odd: number; paths: number }>(`(() => {
      const all = new DOMParser().parseFromString(${JSON.stringify(svg)}, "image/svg+xml");
      return { words: all.documentElement.textContent, odd: all.querySelectorAll("script, parsererror, foreignObject, img").length, paths: all.querySelectorAll("path").length };
    })()`);
    // The name of a drink is what somebody would write to run something here.
    assert(seen.words.startsWith("Stacked") && seen.words.includes(HOSTILE), seen.words);
    assert.deepEqual([seen.odd, seen.paths > 1], [0, true]);

    // The marked words and the pixels of the image are in it too.
    const marked = await drawing("Text with marks", "text-with-marks.svg");
    assert(marked.includes("flat white") && marked.includes("harbour") && !marked.includes("<img"), marked);
    const image = await drawing("Image with marks", "image-with-marks.svg");
    assert(/<image [^>]*href="data:image\/png;base64,/.test(image) && !image.includes("<img"), image.slice(0, 2000));
    // A name that is cut on the page is cut there too.
    assert(/>&lt;img[^<]*…</.test(image), image.replace(/href="[^"]*"/g, ""));

    await saved("Stacked", "Save as picture (PNG)", "stacked.png");
    const [wide, high, colour] = await browser.js<[number, number, string]>(`(async () => {
      const picture = await createImageBitmap(window.given_["stacked.png"]);
      const canvas = document.createElement("canvas");
      const pen = canvas.getContext("2d");
      pen.drawImage(picture, 0, 0);
      return [picture.width, picture.height, [...pen.getImageData(4, 4, 1, 1).data].join(", ")];
    })()`);
    const shown = await browser.js<{ width: number; colour: string }>(
      `((card) => ({ width: card.getBoundingClientRect().width, colour: getComputedStyle(card).backgroundColor }))(document.querySelector("${cardOf("Stacked")}"))`,
    );
    assert.equal(wide, Math.round(shown.width * 3));
    assert(high > 600, String(high));
    assert.equal(`rgb(${colour.replace(/, 255$/, "")})`, shown.colour);
    assert.equal(await browser.js("window.isHtml"), undefined);
  });

  test(`${name}: what is saved ends where the page cuts it, and says what is left out`, async () => {
    /** Which words of the drawing somebody can see, and those that lie outside of a place of the card. */
    const seen = (svg: string, card: string, place: string) => browser.js<{ inside: number; outside: string[] }>(`(() => {
      const box = document.createElement("div");
      box.style.cssText = "position:fixed;inset:0;z-index:99;background:black";
      box.innerHTML = ${JSON.stringify(svg)};
      const [card, area] = ["${card}", "${card} ${place}"].map((one) => document.querySelector(one).getBoundingClientRect());
      document.body.append(box);
      const [bottom, right] = [area.bottom - card.top, area.right - card.left];
      // The line below it is not cut.
      const now = document.querySelector("${card} .part-now")?.getBoundingClientRect().top - card.top;
      const found = { inside: 0, outside: [] };
      for (const one of box.querySelectorAll("text")) {
        const { x, y, width, height } = one.getBoundingClientRect();
        const [left, middle] = [x + 2, y + height / 2];
        if (middle > now) continue;
        if (!one.contains(document.elementFromPoint(left, middle))) continue;
        if (middle > area.top - card.top && middle < bottom && left < right) found.inside += 1;
        else if (middle > area.top - card.top && one.textContent.trim() !== "") found.outside.push(one.textContent);
      }
      box.remove();
      return found;
    })()`);
    const text = cardOf("Text with marks");
    await browser.js(`(document.querySelector("${text} .part-words").style.cssText = "max-height:40px;width:160px", 1)`);
    const long = await seen(await drawing("Text with marks", "text-with-marks.svg"), text, ".part-scroll");
    assert(long.inside > 0, "nothing of the text is there");
    assert.deepEqual(long.outside, []);
    await browser.js(`(document.querySelector("${text} .part-words").style.cssText = "", 1)`);

    const table = cardOf("Table with bars");
    await browser.js(`(document.querySelector("${table} .part-scroll").style.width = "120px", 1)`);
    const wide = await seen(await drawing("Table with bars", "table-with-bars.svg"), table, ".part-scroll");
    assert(wide.inside > 0, "nothing of the table is there");
    assert.deepEqual(wide.outside, []);
    await browser.js(`(document.querySelector("${table} .part-scroll").style.width = "", 1)`);

    const first = `${cardOf("Stacked")} .part-legend li:first-child button`;
    await click(browser, first);
    await until(browser, `document.querySelector("${first}").ariaPressed === "false"`);
    const look = await (async (svg) => browser.js<string[]>(`(() => {
      const all = new DOMParser().parseFromString(${JSON.stringify(svg)}, "image/svg+xml");
      const word = [...all.querySelectorAll("text")].find((one) => one.textContent === "Coffee");
      return [word.getAttribute("text-decoration"), word.closest("g")?.getAttribute("opacity")];
    })()`))(await drawing("Stacked", "stacked.svg"));
    assert.deepEqual(look, ["line-through", "0.45"]);
    await click(browser, first);
    await until(browser, `document.querySelector("${first}").ariaPressed === "true"`);
  });

  test(`${name}: an image that was broken shows after it was repaired`, async () => {
    if (served.folder === null) return;
    const file = join(served.folder, "photos/more/cake.png");
    const card = cardOf("Images beside each other");
    const good = IMAGES["photos/more/cake.png"]!;
    // The project is looked at again, and the card asks again, as after a run.
    const say = () => served.change!("cakrawala.toml", (project) => `${project}\n# Changed.\n`);
    writeFileSync(file, good.slice(0, 20));
    say();
    await until(browser, `document.querySelector("${card} .part-no-image")?.textContent.startsWith("This is no image")`);
    writeFileSync(file, good);
    say();
    await until(browser, `[...document.querySelectorAll("${card} img")].filter((one) => one.naturalWidth > 0).length === 2`);
  });

  test(`${name}: a note stands as close to the title as what the chart says itself`, async () => {
    const apart = (card: string, line: string) => browser.js<number>(`(([title, line]) => line.top - title.bottom)(
      ["${card} .title-line", "${card} ${line}"].map((one) => document.querySelector(one).getBoundingClientRect()))`);
    const noted = cardOf(EXAMPLES.find(({ note }) => note !== undefined)!.title);
    const [note, about] = [await apart(noted, ".card-note"), await apart(cardOf("Stacked"), ".part-about")];
    assert.equal(note, about);
  });

  test(`${name}: a long name in a legend begins on the left and has its own room`, async () => {
    const card = `.views .view-card:nth-child(${EXAMPLES.findIndex(({ title }) => title === "Stacked") + 1})`;
    const { signs, isApart } = await browser.js<{ signs: number[]; isApart: boolean }>(`(() => {
      const legend = document.querySelector("${card} .part-legend");
      const all = [...legend.querySelectorAll("li")];
      const words = document.createRange();
      words.selectNodeContents(all.at(-1));
      return {
        signs: all.map((one) => Math.round(one.querySelector("i").getBoundingClientRect().x)),
        isApart: words.getBoundingClientRect().bottom <= legend.getBoundingClientRect().bottom,
      };
    })()`);
    assert.equal(signs[0], signs[1]);
    assert(isApart);
  });

  test(`${name}: a long note goes on below, also in a narrow panel`, async () => {
    const at = EXAMPLES.findIndex(({ note }) => note !== undefined);
    const fits = `(({ height, right }, card) => height > 30 && right <= card.right)(
      document.querySelector(".views .view-card:nth-child(${at + 1}) .card-note").getBoundingClientRect(),
      document.querySelector(".views .view-card:nth-child(${at + 1})").getBoundingClientRect())`;
    assert(await browser.js(fits));
    await browser.open(served.address, 560, 1500);
    await until(browser, `document.querySelector(".views .card-note")`);
    assert(await browser.js(fits));
  });
}
