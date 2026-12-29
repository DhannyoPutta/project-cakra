// A table in another order, and only some of its rows.

import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { browsers, nap, type Browser } from "./browser.ts";
import { click, tab, text, until } from "./hands.ts";
import { HOSTILE, runEach, serveProject, type Served } from "./project.ts";

const MANY = ".sift-bar .many";
const SEARCH = ".sift-bar input";

let served: Served;
before(async () => {
  served = await serveProject("TABLE");
  await runEach(served.address);
});
after(() => served?.close());

for (const { name, start } of browsers) {
  let browser: Browser;
  before(async () => {
    browser = await start();
  });
  after(() => browser.close());

  const show = async (step: string) => {
    await browser.open("about:blank", 1300, 1000);
    await browser.open(served.address, 1300, 1000);
    await until(browser, `document.querySelector('[data-card="${step}"]')`);
    await click(browser, `[data-card="${step}"]`);
    await until(browser, `document.querySelector(".body table")`);
  };
  const says = (where: string, words: string) =>
    until(browser, `document.querySelector(${JSON.stringify(where)})?.textContent === ${JSON.stringify(words)}`, `${words} in ${where}`);
  const type = async (words: string) => {
    for (const letter of words) await browser.key(letter);
  };
  /** The first texts in a column, counted from 1. */
  const column = (at: number, most = 3) => browser.js<string[]>(
    `[...document.querySelectorAll(".sifted tbody td:nth-child(${at})")].slice(0, ${most}).map((one) => one.textContent)`);
  const starts = (at: number, words: string[]) =>
    until(browser, `${JSON.stringify(words)}.every((words, i) => document.querySelectorAll(".sifted tbody td:nth-child(${at})")[i]?.textContent === words)`, `${words} in column ${at}`);
  const sort = (column: string) => `[title="Sort by ${column}"]`;
  const filter = (column: string) => `[aria-label="Filter ${column}"].part-button`;

  /** How far the middle of a large letter in one is from that in the other. */
  const apart = (one: string, other: string) => browser.js<number>(`(() => {
    const [a, b] = [${JSON.stringify(one)}, ${JSON.stringify(other)}].map((where) => {
      const place = document.querySelector(where);
      // An empty box stands on the line of the letters.
      const box = document.createElement("i");
      box.style.cssText = "display:inline-block;width:0;height:0";
      place.append(box);
      const { bottom } = box.getBoundingClientRect();
      box.remove();
      const pen = document.createElement("canvas").getContext("2d");
      const { fontWeight, fontSize, fontFamily } = getComputedStyle(place);
      pen.font = [fontWeight, fontSize, fontFamily].join(" ");
      return bottom - pen.measureText("H").actualBoundingBoxAscent / 2;
    });
    return Math.abs(a - b);
  })()`);

  test(`${name}: a click on the name of a column sorts the whole table`, async () => {
    await show("visits");
    await says(MANY, "600 rows, 5 columns");
    // Those that are the name of something have no separators.
    assert.deepEqual([await column(1, 1), await column(4, 2)], [["10001"], ["0", "1,190,000"]]);
    await click(browser, sort("visitors"));
    await starts(4, ["0", "10,000", "20,000"]);
    assert.equal(await browser.js(`document.querySelector("th:nth-child(4)").ariaSort`), "ascending");
    await click(browser, sort("visitors"));
    await starts(4, ["5,990,000", "5,980,000"]);
    // The next rows go on in that order.
    await browser.js(`(document.querySelector(".body").scrollTop = 1e6, 1)`);
    await until(browser, `document.querySelectorAll(".sifted tbody tr").length > 100`);
    const all = (await column(4, 600)).map((one) => Number(one.replaceAll(",", "")));
    assert.deepEqual(all, all.map((_, i) => 5_990_000 - 10_000 * i));
    // The first line and the search stay in sight.
    const tops = await browser.js<number[]>(`[".body", ".sift-bar", ".sifted th"].map((one) => document.querySelector(one).getBoundingClientRect().top)`);
    assert(tops[1]! - tops[0]! < 3 && tops[2]! - tops[0]! < 48, String(tops));
    await browser.js(`(document.querySelector(".body").scrollTop = 0, 1)`);
    await click(browser, sort("visitors"));
    await starts(4, ["0", "1,190,000"]);
    assert.equal(await browser.js(`document.querySelector("[aria-sort]") === null`), true);
  });

  test(`${name}: the middle of the name of a step and of its tabs is on one line`, async () => {
    await show("few");
    assert((await apart(".step h2", ".step .part-tab")) < 0.3);
    // The name is marked, or it would look like a tab. A skin can change that.
    const look = () => browser.js<string[]>(`(({ backgroundColor, borderTopColor }) => [backgroundColor, borderTopColor])(getComputedStyle(document.querySelector(".step h2")))`);
    assert.deepEqual(await look(), ["rgb(38, 38, 38)", "rgb(90, 90, 90)"]);
    await browser.js(`(["title", "titleEdge"].forEach((one) => document.documentElement.style.setProperty("--colours-" + one, "transparent")), 1)`);
    assert.deepEqual(await look(), ["rgba(0, 0, 0, 0)", "rgba(0, 0, 0, 0)"]);
    // The line below the open tab is on the edge of the row.
    assert.equal(await browser.js(`(() => {
      const [open, row] = ['.part-tabs [aria-selected="true"]', ".step .part-bar"].map((one) => document.querySelector(one).getBoundingClientRect().bottom);
      return Math.abs(open - row) < 1;
    })()`), true);
  });

  test(`${name}: a table has a title`, async () => {
    await show("few");
    await says(".called h3", "few");
    await says(".called span", "from few.sql");
    await says(MANY, "2 rows, 2 columns");
    // Letters of two sizes, each on a whole pixel.
    assert((await apart(".called h3", ".called span")) <= 1);
    await click(browser, `[data-card="visits"]`);
    await says(".called h3", "visits.csv");
    // How many there are stands there once, and not in the row of the tabs too.
    assert.equal(await browser.js(`document.querySelector(".step .part-bar").textContent.includes("600")`), false);
    // The band with the names is as wide as the panel, and nothing has to scroll sideways.
    const [band, panel, isWide] = await browser.js<[number, number, boolean]>(`(() => {
      const body = document.querySelector(".body");
      return [document.querySelector("thead").getBoundingClientRect().width, body.clientWidth, body.scrollWidth > body.clientWidth];
    })()`);
    assert.deepEqual([Math.abs(band - panel) < 1, isWide], [true, false]);
  });

  test(`${name}: the first and the last day are picked in a calendar`, async () => {
    await show("visits");
    await click(browser, filter("day"));
    // It opens where the days of the column are, and all of it is in sight.
    await until(browser, `document.querySelector(".part-popup .part-month")?.textContent === "January 2026"`);
    const hidden = `(({ scrollHeight, clientHeight }) => scrollHeight - clientHeight)(document.querySelector(".part-popup"))`;
    assert.equal(await browser.js(hidden), 0);
    await click(browser, `.part-popup [aria-label="12 January 2026"]`);
    await says(".chips li span", "day: from 2026-01-12");
    await click(browser, `.part-popup [aria-label="14 January 2026"]`);
    await says(".chips li span", "day: 2026-01-12 to 2026-01-14");
    // The fields say the same.
    assert.deepEqual(await browser.js(`[...document.querySelectorAll(".ends input")].map((one) => one.value)`), ["2026-01-12", "2026-01-14"]);
    await until(browser, `!document.querySelector("${MANY}").textContent.startsWith("600")`);
    assert((await column(2, 600)).every((day) => day >= "2026-01-12" && day <= "2026-01-14"));
    // A time that was typed stays when the other end is picked.
    await browser.js(`((one) => (one.focus(), one.select(), 1))(document.querySelectorAll(".ends input")[1])`);
    await type("2026-01-14 09:30");
    await click(browser, `.part-popup [aria-label="11 January 2026"]`);
    await until(browser, `document.querySelector(".ends input").value === "2026-01-11"`);
    assert.equal(await browser.js(`document.querySelectorAll(".ends input")[1].value`), "2026-01-14 09:30");
    await browser.key("Escape");
    await click(browser, ".chips .part-button");
  });

  test(`${name}: filters of several columns and the search work together`, async () => {
    await show("visits");
    await click(browser, filter("shop"));
    await until(browser, `document.querySelectorAll(".values-of label").length === 5`);
    // All of the menu is in sight, also when its values came later.
    await until(browser, `(() => {
      const [menu, panel] = [".part-popup", ".panel.step"].map((one) => document.querySelector(one).getBoundingClientRect());
      return menu.top >= panel.top && menu.bottom <= panel.bottom + 1;
    })()`, "all of the menu in sight");
    await click(browser, ".values-of label:nth-child(1) input");
    await says(MANY, "0 of 600 rows");
    await says(".sifted > p", "No row fits.");
    await click(browser, ".values-of label:nth-child(2) input");
    await click(browser, ".values-of label:nth-child(5) input");
    await says(MANY, "300 of 600 rows");
    await says(".chips li span", "shop: airport, empty");
    await browser.key("Escape");
    assert.equal(await browser.js(`document.activeElement.matches('${filter("shop")}')`), true);

    await click(browser, filter("visitors"));
    await until(browser, `document.activeElement?.matches(".ends input")`);
    await type("1,000,000");
    await says(".chips li:nth-child(2) span", "visitors: from 1,000,000");
    await says(MANY, "250 of 600 rows");
    await browser.key("Escape");
    await click(browser, filter("day"));
    await until(browser, `document.activeElement?.matches(".ends input")`);
    await browser.key("Tab");
    // What is only half there is no mistake, and changes nothing yet.
    await type("2026-0");
    await until(browser, `document.activeElement.ariaInvalid === "true" || document.activeElement.getAttribute("aria-invalid") === "true"`);
    await nap(400);
    assert.equal(await text(browser, MANY), "250 of 600 rows");
    await type("2");
    await until(browser, `/^\\d+ of 600 rows$/.test(document.querySelector("${MANY}").textContent) && !document.querySelector("${MANY}").textContent.startsWith("250")`);
    assert((await column(2, 600)).every((day) => day < "2026-03"));
    await browser.key("Escape");

    await click(browser, SEARCH);
    await type("AIRPORT");
    await until(browser, `[...document.querySelectorAll(".sifted tbody td:nth-child(3)")].every((one) => one.textContent === "airport")`);
    // It stays while one looks at something else.
    const many = await text(browser, MANY);
    await click(browser, tab("Setup"));
    await until(browser, `!document.querySelector(".sifted")`);
    await click(browser, tab("Result"));
    await says(MANY, many);
    assert.equal(await browser.js(`document.querySelector("${SEARCH}").value`), "AIRPORT");

    for (let left = 3; left > 0; left -= 1) {
      await until(browser, `document.querySelectorAll(".chips li").length === ${left}`);
      await click(browser, ".chips li:first-child .part-button");
    }
    await says(MANY, "150 of 600 rows");
  });

  test(`${name}: a column with too many values is filtered by a part of the text`, async () => {
    await show("visits");
    await click(browser, filter("note"));
    await until(browser, `document.querySelector('[aria-label="Text that it has"]')`);
    await click(browser, `[aria-label="Text that it has"]`);
    await type("Text 59");
    await says(MANY, "11 of 600 rows");
  });

  test(`${name}: names and values from a project are only text`, async () => {
    await show("few");
    await until(browser, `document.querySelectorAll(".order").length === 2`);
    assert.equal(await browser.js(`document.querySelectorAll(".order")[1].firstChild.data`), HOSTILE);
    await click(browser, "th:nth-child(2) .order");
    await starts(2, [HOSTILE, "other"]);
    await click(browser, "th:nth-child(2) .part-button");
    await until(browser, `document.querySelectorAll(".values-of label").length === 3`);
    await click(browser, ".values-of label:nth-child(3) input");
    await says(MANY, "1 of 2 rows");
    assert.equal(await browser.js(`window.isHtml === undefined && document.querySelector("from-project") === null`), true);
  });

  test(`${name}: a large table says how heavy it is before all of it is read`, async () => {
    await show("large");
    await says(MANY, "40,000,000 rows, 3 columns");
    await click(browser, sort("c"));
    await until(browser, `document.querySelector(".sift-ask")`);
    assert.match(await text(browser, ".sift-ask p"), /^Sorting by c reads all of large: Medium, \d.*B\.$/);
    // Nothing happened yet, and it can stay like that.
    assert.deepEqual(await column(3, 2), ["0", "1"]);
    await click(browser, ".sift-ask [data-kind=plain]");
    await until(browser, `!document.querySelector(".sift-ask") && !document.querySelector("[aria-sort]")`);
    // To list the values, they are read too.
    await click(browser, filter("b"));
    await until(browser, `document.querySelector(".sift-ask")?.textContent.includes("Filtering by b")`);
    await click(browser, ".sift-ask [data-kind=plain]");
    await until(browser, `!document.querySelector(".sift-ask")`);
    await click(browser, filter("a"));
    await until(browser, `document.activeElement?.matches(".ends input")`);
    await type("1");
    await until(browser, `document.querySelector(".sift-ask")?.textContent.includes("Filtering by a") && !document.querySelector(".part-popup")`);
    await click(browser, ".sift-ask [data-kind=plain]");
    await until(browser, `!document.querySelector(".chips")`);
    await click(browser, sort("c"));
    await until(browser, `document.querySelector(".sift-ask")`);
    await click(browser, ".sift-ask [data-kind=main]");
    await starts(3, ["0", "1"]);
    await until(browser, `!document.querySelector(".sift-ask") && document.querySelector("[aria-sort]")`);
    // It asks only once for a table.
    await click(browser, sort("c"));
    await starts(3, ["39,999,999", "39,999,998"]);
    assert.equal(await browser.js(`document.querySelector(".sift-ask") === null`), true);
    // Also after a look at something else.
    await click(browser, tab("Setup"));
    await until(browser, `!document.querySelector(".sifted")`);
    await click(browser, tab("Result"));
    await starts(3, ["39,999,999", "39,999,998"]);
    // And after another file of the project changed. Then the table is read again.
    if (!served.change) return;
    await browser.js(`(window.asked = [], window.ask = window.fetch, window.fetch = (path, options) => {
      if (options?.method === "POST" && /large\\/rows$/.test(path)) window.asked.push(JSON.parse(options.body).knows);
      return window.ask(path, options);
    }, 1)`);
    served.change("few.sql", (text) => `${text}-- Another line.\n`);
    await until(browser, "window.asked.length > 0");
    await nap(500);
    assert.equal(await browser.js(`document.querySelector(".sift-ask") === null`), true, "it asks by itself");
    assert.equal(await browser.js("window.asked.every(Boolean)"), true);
  });

  test(`${name}: a late answer never takes the place of what was asked last`, async () => {
    await show("large");
    await click(browser, sort("c"));
    await until(browser, `document.querySelector(".sift-ask")`);
    // The first one after the yes comes last, if nobody stops it.
    await browser.js(`(window.ask = window.fetch, window.fetch = (path, options) => {
      if (window.first || options?.method !== "POST" || !/rows$/.test(path)) return window.ask(path, options);
      window.first = options.signal;
      const late = new Promise((done) => setTimeout(done, 3000)).then(() => window.isLate = true);
      return Promise.all([window.ask(path, options), late]).then(([answer]) => answer);
    }, 1)`);
    await click(browser, ".sift-ask [data-kind=main]");
    await until(browser, "window.first");
    await click(browser, sort("c"));
    await starts(3, ["39,999,999", "39,999,998"]);
    assert.equal(await browser.js("window.first.aborted"), true);
    await until(browser, "window.isLate");
    await nap(200);
    assert.deepEqual(await column(3, 2), ["39,999,999", "39,999,998"]);
  });

  test(`${name}: what the page says about a table is in sight further down too`, async () => {
    await show("large");
    const isInSight = (where: string) => until(browser, `(() => {
      const [it, body] = ["${where}", ".body"].map((one) => document.querySelector(one)?.getBoundingClientRect());
      const top = it && document.elementFromPoint(it.x + 5, it.y + it.height / 2);
      return it && it.top >= body.top && it.bottom <= body.bottom && top.closest("${where}");
    })()`, `${where} in sight`);
    await browser.js(`(document.querySelector(".body").scrollTop = 2000, 1)`);
    await isInSight("th .order");
    await click(browser, sort("a"));
    await isInSight(".sift-ask");
    await click(browser, ".sift-ask [data-kind=plain]");
    await until(browser, `!document.querySelector(".sift-ask")`);
    // More rows still come, or it says why not.
    await browser.js(`(window.ask = window.fetch, window.fetch = (path, options) => /rows\\?/.test(path)
      ? Promise.reject(new Error("no more")) : window.ask(path, options), 1)`);
    await browser.js(`(document.querySelector(".body").scrollTop = 1e6, 1)`);
    await isInSight(".sift-trouble");
  });

  test(`${name}: the next rows can be stopped too, and belong to what one sees`, async () => {
    await show("visits");
    await click(browser, sort("visitors"));
    await starts(4, ["0", "10,000"]);
    await browser.js(`(window.asked = [], window.ask = window.fetch, window.fetch = (path, options) => {
      const isRows = options?.method === "POST" && /rows$/.test(path);
      if (isRows) window.asked.push(JSON.parse(options.body));
      return isRows && window.asked.at(-1).from > 0
        ? new Promise((_, no) => options.signal.addEventListener("abort", () => (window.isGone = true, no(options.signal.reason))))
        : window.ask(path, options);
    }, 1)`);
    await browser.js(`(document.querySelector(".body").scrollTop = 1e6, 1)`);
    await says(MANY, "Reading all rows…");
    await click(browser, ".sift-bar .part-button");
    await says(MANY, "600 rows, 5 columns");
    assert.equal(await browser.js("window.isGone"), true);
    // While one types, the end of the old rows asks for nothing.
    await browser.js(`(window.asked = [], 1)`);
    await click(browser, SEARCH);
    await browser.key("t");
    await browser.js(`(document.querySelector(".body").scrollTop = 0, document.querySelector(".body").scrollTop = 1e6, 1)`);
    await nap(100);
    assert.deepEqual(await browser.js("window.asked"), []);
  });

  test(`${name}: what takes long can be stopped`, async () => {
    await show("visits");
    await browser.js(`(window.ask = window.fetch, window.fetch = (path, options) => options?.method === "POST" && /rows$/.test(path)
      ? new Promise((_, no) => options.signal.addEventListener("abort", () => (window.isGone = true, no(options.signal.reason))))
      : window.ask(path, options), 1)`);
    await click(browser, sort("visitors"));
    await says(MANY, "Reading all rows…");
    await click(browser, ".sift-bar .part-button");
    await says(MANY, "600 rows, 5 columns");
    assert.equal(await browser.js("window.isGone"), true);
    assert.equal(await browser.js(`document.querySelector("[aria-sort]") === null`), true);
    assert.deepEqual(await column(1, 1), ["10001"]);
  });
}
