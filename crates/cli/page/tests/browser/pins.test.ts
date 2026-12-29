// Charts on the canvas, beside the steps whose results they draw.

import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { browsers, nap, type Browser } from "./browser.ts";
import { click, still, tab, text, until } from "./hands.ts";
import { changeSteps, HOSTILE, putBack, serveProject, stateOf, writeCode, type Served } from "./project.ts";

type At = { x: number; y: number };

const card = (name: string) => `[data-card="${name}"]`;
const chart = (name: string) => card(`chart-${name}`);
const is = (selector: string) => `document.querySelector(${JSON.stringify(selector)})`;
const CODE = "SELECT day, cups, strftime(day, '%d') AS name FROM sales ORDER BY day\n";

for (const { name, start } of browsers) {
  let browser: Browser;
  let served: Served;
  before(async () => {
    served = await serveProject("PINS", true);
    await putBack(served.address);
    browser = await start();
    await browser.open("about:blank", 1440, 1500);
    await browser.open(served.address, 1440, 1500);
    await until(browser, is(card("never")));
    await until(browser, `${is(card("daily"))}.textContent.includes("28 rows")`);
    await still(browser);
  });
  after(async () => {
    await browser.close();
    served.close();
  });

  const boxOf = (selector: string) =>
    browser.js<At & { width: number; height: number }>(`(({ x, y, width, height }) => ({ x, y, width, height }))(${is(selector)}.getBoundingClientRect())`);
  const middleOf = async (selector: string): Promise<At> => {
    const { x, y, width, height } = await boxOf(selector);
    return { x: x + width / 2, y: y + height / 2 };
  };
  const drag = async (from: At, to: At) => {
    await browser.mouse("move", from.x, from.y);
    await browser.mouse("down", from.x, from.y);
    for (let i = 1; i <= 5; i += 1) await browser.mouse("move", from.x + ((to.x - from.x) * i) / 5, from.y + ((to.y - from.y) * i) / 5);
    await browser.mouse("up", to.x, to.y);
  };
  const outOf = async (step: string): Promise<At> => {
    const [own, port] = [await boxOf(card(step)), await boxOf(`${card(step)} .port.out`)];
    return { x: own.x + own.width, y: port.y + port.height / 2 };
  };
  /** With room for a chart, and not at the edge, where the board would move. */
  const emptyPlace = () =>
    browser.js<At>(`(() => {
      const board = ${is(".canvas")}.getBoundingClientRect();
      const cards = [...document.querySelectorAll("[data-card]")].map((card) => card.getBoundingClientRect());
      for (let y = board.top + 60; y < board.bottom - 240; y += 15) for (let x = board.left + 60; x < board.right - 380; x += 20) {
        if (!cards.some((card) => x + 340 > card.left && x < card.right + 40 && y + 220 > card.top && y - 60 < card.bottom)) return { x, y };
      }
    })()`);
  const pull = async (step: string) => {
    await browser.js(`([...document.querySelectorAll(".corner button")].find(({ textContent }) => textContent === "See all").click(), 1)`);
    await still(browser);
    const at = await emptyPlace();
    await drag(await outOf(step), at);
    await until(browser, is(".on-board"));
    return at;
  };
  const type = async (words: string) => {
    for (const letter of words) await browser.key(letter);
  };
  const charts = async () => (await stateOf(served.address)).charts;
  const ran = async () => (await stateOf(served.address)).steps!.map(({ name, standing }) => [name, standing.ran_at]);
  /** The value at one place of a chart, with the arrow keys. */
  const value = async (name: string, at: number, words: string) => {
    const plot = `${chart(name)} .part-answers`;
    await until(browser, is(plot));
    for (let tries = 0; ; tries += 1) {
      await browser.js(`(${is(plot)}.focus(), 1)`);
      for (let i = 0; i < at; i += 1) await browser.key("ArrowRight");
      await nap(60);
      const now = await text(browser, `${plot} .part-tip`);
      await browser.js("(document.activeElement.blur(), 1)");
      if (now === words) return;
      assert(tries < 60, `never ${words}, but ${now}`);
      await nap(100);
    }
  };
  const act = async (name: string, words: string) => {
    await click(browser, `${chart(name)} .more`);
    const line = `[...document.querySelectorAll("[role=menuitem]")].find((one) => one.textContent === ${JSON.stringify(words)})`;
    await until(browser, line);
    const at = await browser.js<At>(`(({ x, y, width, height }) => ({ x: x + width / 2, y: y + height / 2 }))(${line}.getBoundingClientRect())`);
    await browser.mouse("move", at.x, at.y);
    await browser.mouse("down", at.x, at.y);
    await browser.mouse("up", at.x, at.y);
  };

  test(`${name}: a wire to an empty place gives a chart, which follows its step without a click`, async () => {
    const at = await pull("daily");
    assert.equal(await text(browser, ".new-chart b"), "Chart of daily");
    await until(browser, is(".new-chart .tile"));
    // A column with days, so first of all a line over time.
    assert.equal(await text(browser, ".new-chart .tile"), "Line chart");
    const before = await ran();
    await click(browser, ".new-chart .tile");
    await until(browser, `${is(`${chart("line_chart")} path.part-line`)} && !${is(".on-board")}`);
    await value("line_chart", 3, "3 November 2026cups3");
    assert.deepEqual(await ran(), before);
    const [made] = await charts();
    assert.deepEqual(made!.cards[0]!.show, { part: "line_chart", settings: { from: "daily", across: "day", of: "cups" }, line: 1 });
    // Its connection point is where the wire was let go, on the grid.
    const zoom = await browser.js<number>(`new DOMMatrix(getComputedStyle(${is(".world")}).transform).a`);
    const box = await boxOf(chart("line_chart"));
    assert(Math.abs(box.x - at.x) < 21 * zoom && Math.abs(box.y + 20 * zoom - at.y) < 21 * zoom, JSON.stringify({ at, box, zoom }));
    assert.equal(await browser.js(`document.querySelectorAll('.wires path[data-on]').length > 0`), true);
    // The panel is about the step that feeds it.
    assert.equal(await text(browser, ".step h2"), "daily");

    await writeCode(served.address, "daily", CODE.replace("cups,", "cups * 10 AS cups,"));
    await value("line_chart", 3, "3 November 2026cups30");
  });

  test(`${name}: one result feeds several charts, also from the button`, async () => {
    await click(browser, card("daily"));
    await browser.js(`([...document.querySelectorAll(".corner button")].find(({ textContent }) => textContent === "+ Chart").click(), 1)`);
    await until(browser, `document.activeElement?.matches(".new-chart input")`);
    assert.equal(await browser.js(`${is(".new-chart .part-list")}.dataset.value`), "daily");
    await type("spread");
    await until(browser, `${is(".new-chart .tile")}?.textContent === "Histogram"`);
    await browser.key("Enter");
    await until(browser, is(`${chart("histogram")} path.part-bars`));
    assert.deepEqual((await charts()).map(({ name }) => name), ["histogram", "line_chart"]);
    // Beside each other, and none on another card.
    await still(browser);
    const boxes = await browser.js<(At & { width: number; height: number })[]>(
      `[...document.querySelectorAll("[data-card]")].map((one) => (({ x, y, width, height }) => ({ x, y, width, height }))(one.getBoundingClientRect()))`);
    boxes.forEach((one, i) => boxes.slice(i + 1).forEach((other) => {
      const isApart = one.x + one.width <= other.x || other.x + other.width <= one.x || one.y + one.height <= other.y || other.y + other.height <= one.y;
      assert(isApart, JSON.stringify([one, other]));
    }));
  });

  test(`${name}: what is under the pointer is right at every size, and a drag moves the card`, async () => {
    const plot = `${chart("line_chart")} .part-answers`;
    await browser.js(`([...document.querySelectorAll(".corner button")].find(({ textContent }) => textContent === "100%").click(), 1)`);
    await click(browser, `.corner [aria-label="Smaller"]`);
    await click(browser, `.corner [aria-label="Smaller"]`);
    await still(browser);
    const zoom = await browser.js<number>(`new DOMMatrix(getComputedStyle(${is(".world")}).transform).a`);
    assert(zoom < 0.8, String(zoom));
    await browser.js(`(${is(chart("line_chart"))}.focus({ preventScroll: true }), 1)`);
    await still(browser);
    const { x, y, height } = await boxOf(plot);
    const right = await browser.js<number>(`${is(`${plot} .part-across`)}.getBoundingClientRect().width`);
    // The last day is at the right end of the lines.
    await browser.mouse("move", x + right - 2, y + height / 2);
    await until(browser, `${is(`${plot} .part-tip b`)}?.textContent === "28 November 2026"`);

    const before = await boxOf(chart("line_chart"));
    const from = { x: x + right / 2, y: y + height / 2 };
    const place = await emptyPlace();
    const by = { x: place.x - before.x, y: place.y - before.y };
    await drag(from, { x: from.x + by.x, y: from.y + by.y });
    await still(browser);
    const now = await boxOf(chart("line_chart"));
    assert(Math.abs(now.x - place.x) <= 21 * zoom && Math.abs(now.y - place.y) <= 21 * zoom, JSON.stringify({ place, now }));
    // The drag was for the card, so no box of values stays.
    assert.equal(await browser.js(is(".part-tip[data-kept]")), null);
    assert((await stateOf(served.address)).places["chart-line_chart"]);
    // A press keeps one.
    const at = await middleOf(plot);
    await browser.mouse("move", at.x, at.y);
    await browser.mouse("down", at.x, at.y);
    await browser.mouse("up", at.x, at.y);
    await until(browser, is(".part-tip[data-kept]"));
    await click(browser, ".part-tip-close");
    await until(browser, `!${is(".part-tip[data-kept]")}`);
  });

  test(`${name}: the keyboard goes to a chart, moves it and tidies it up`, async () => {
    const one = chart("histogram");
    await browser.js(`(${is(one)}.focus(), 1)`);
    await still(browser);
    const before = await browser.js<string>(`${is(one)}.style.left`);
    await browser.key("ArrowRight");
    await until(browser, `parseFloat(${is(one)}.style.left) === ${parseFloat(before) + 20}`);
    await browser.key("Enter");
    await until(browser, is(`${one}[data-chosen]`));
    assert.equal(await browser.js(`${is(one)}.getAttribute("aria-label")`), "Chart Histogram, chosen");
    await browser.js(`([...document.querySelectorAll(".corner button")].find(({ textContent }) => textContent === "Tidy up").click(), 1)`);
    await until(browser, `parseFloat(${is(one)}.style.left) !== ${parseFloat(before) + 20}`);
    for (let tries = 0; Object.keys((await stateOf(served.address)).places).length > 0; tries += 1) {
      assert(tries < 60);
      await nap(50);
    }
  });

  test(`${name}: a chart that is saved has the colour of its card behind it`, async () => {
    await browser.js(`((real) => {
      URL.createObjectURL = (blob) => { window.blob_ = blob; return real.call(URL, blob); };
      HTMLAnchorElement.prototype.click = function () { window.given_ = window.blob_; };
      return 1;
    })(URL.createObjectURL)`);
    await act("histogram", "Save as drawing (SVG)");
    await until(browser, "window.given_");
    const [paper, card] = await browser.js<string[]>(`(async () => [
      /<rect [^>]*fill="([^"]*)"/.exec(await window.given_.text())[1], getComputedStyle(${is(chart("histogram"))}).backgroundColor])()`);
    assert.equal(paper, card);
  });

  test(`${name}: a chart becomes another one, and no step runs for it`, async () => {
    const before = await ran();
    await act("histogram", "Change");
    await until(browser, is(".card-form"));
    const press = async (words: string) => {
      const button = `[...document.querySelectorAll(".area button")].find((one) => one.textContent === ${JSON.stringify(words)})`;
      await until(browser, button, words);
      await browser.js(`(${button}.click(), 1)`);
    };
    await press("Another part");
    await press("Box plot");
    await until(browser, is(`.area .view-card path.part-boxes`));
    await press("Save card");
    await until(browser, is(`${chart("histogram")} path.part-boxes`));
    assert.equal((await charts())[0]!.cards[0]!.show!.part, "box_plot");
    // Then the panel is about the step again.
    await until(browser, `${is(".step h2")}?.textContent === "daily"`);
    assert.deepEqual(await ran(), before);
  });

  test(`${name}: far away a chart shows its title and its picture, or that it has a mistake`, async () => {
    const one = chart("line_chart");
    const see = (zoom: number) => browser.js(`(async () => {
      const [glass, world] = [${is(".glass")}, () => new DOMMatrix(getComputedStyle(${is(".world")}).transform).a];
      const { x, y } = glass.getBoundingClientRect();
      for (let i = 0; i < 80 && Math.abs(world() - ${zoom}) > 0.03; i += 1) {
        glass.dispatchEvent(new WheelEvent("wheel", { deltaY: world() > ${zoom} ? 4 : -4, ctrlKey: true, clientX: x + 200, clientY: y + 200, bubbles: true, cancelable: true }));
        await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
      }
      return world();
    })()`).then(() => until(browser, `${is(".canvas")}.hasAttribute("data-simple") === ${zoom < 0.5}`));
    const shows = (selector: string) => browser.js<boolean>(`[...document.querySelectorAll(${JSON.stringify(selector)})].some((one) => one.checkVisibility({ visibilityProperty: true }))`);
    const frame = () => browser.js(`(({ offsetLeft, offsetTop, offsetWidth, offsetHeight }) => [offsetLeft, offsetTop, offsetWidth, offsetHeight])(${is(one)})`);
    await see(0.7);
    await still(browser);
    const before = await frame();
    assert(await shows(`${one} text`) && await shows(`${one} path.part-line`) && await shows(`${one} h3`));
    await see(0.4);
    assert(!(await shows(`${one} text`)) && !(await shows(`${one} .part-about`)) && !(await shows(`${one} button`)));
    assert(await shows(`${one} path.part-line`));
    const title = await browser.js<string[]>(`((style) => [style.content, style.fontSize])(getComputedStyle(${is(one)}, "::before"))`);
    assert.deepEqual(title, ['"Line chart"', "32px"]);
    await still(browser);
    assert.deepEqual(await frame(), before);
    // The keyboard finds nothing in it that nobody sees.
    await browser.js(`(${is(one)}.focus(), 1)`);
    await browser.key("Tab");
    assert.equal(await browser.js(`document.activeElement.closest(${JSON.stringify(one)})`), null);
    const send = (change: object) => browser.js(`(async () => {
      const [start, key] = ${JSON.stringify(served.address)}.split("/#key=");
      const headers = { "Cakrawala-Key": key, "Content-Type": "application/json" };
      return (await fetch(start + "/api/at/1/charts", { method: "POST", headers, body: ${JSON.stringify(JSON.stringify({ change }))} })).status;
    })()`);
    await send({ do: "add", shows: { title: "mugs", draw: [], show: { part: "histogram", settings: { from: "daily", of: "mugs" } } } });
    await until(browser, is(`${chart("mugs")} .wrong`));
    assert.equal(await browser.js(`getComputedStyle(${is(`${chart("mugs")} .wrong`)}, "::after").content`), '"has a mistake"');
    assert(!(await shows(`${chart("mugs")} .wrong`)));
    const { version } = (await charts()).find(({ name }) => name === "mugs")!;
    await send({ do: "delete", chart: "mugs", version });
    await until(browser, `!${is(chart("mugs"))}`);
    await see(0.7);
    assert(await shows(`${one} text`));
  });

  test(`${name}: a file can call it anything, and that is only text`, async () => {
    const [{ name: own, version, cards }] = (await charts()) as [Awaited<ReturnType<typeof charts>>[number]];
    const { line: _, mistake: __, ...shows } = cards[0]!;
    await browser.js(`(async () => {
      const [start, key] = ${JSON.stringify(served.address)}.split("/#key=");
      const change = { do: "set", chart: ${JSON.stringify(own)}, version: ${JSON.stringify(version)}, shows: ${JSON.stringify({ ...shows, title: HOSTILE })} };
      const answer = await fetch(start + "/api/at/1/charts", { method: "POST", headers: { "Cakrawala-Key": key, "Content-Type": "application/json" }, body: JSON.stringify({ change }) });
      return answer.status;
    })()`);
    await until(browser, `${is(`${chart(own)} h3`)}.textContent === ${JSON.stringify(HOSTILE)}`);
    assert.equal(await browser.js("window.isHtml"), undefined);
  });

  test(`${name}: without a table there is only a step, and without a result it says so`, async () => {
    await pull("good");
    assert.equal(await browser.js(is(".new-chart")), null);
    assert.equal(await browser.js(is(".on-board [aria-label='What it leads to']")), null);
    await browser.key("Escape");
    await pull("never");
    await until(browser, is(".on-board [aria-label='What it leads to']"));
    assert.equal(await browser.js(is(".new-chart")), null);
    await browser.js(`([...document.querySelectorAll(".on-board label")].find(({ textContent }) => textContent === "Chart").click(), 1)`);
    await until(browser, is(".new-chart"));
    assert.match(await text(browser, ".new-chart"), /No result yet\. Its columns are known when it ran/);
    await browser.js(`(${is(".new-chart")}.closest(".on-board").querySelector("input").focus(), 1)`);
    await browser.key("Escape");
    await until(browser, `!${is(".on-board")}`);
  });

  test(`${name}: a chart that does not fit the rows says why before it is added`, async () => {
    const before = await charts();
    await browser.js(`([...document.querySelectorAll(".corner button")].find(({ textContent }) => textContent === "+ Chart").click(), 1)`);
    await until(browser, is(".new-chart .tile"));
    await browser.js(`(${is(".new-chart input[type=search], .new-chart input")}.focus(), 1)`);
    await type("ROC");
    await until(browser, `/^ROC curve/.test(${is(".new-chart .tile")}?.textContent)`);
    await browser.key("Enter");
    await until(browser, is(".area .card-form"));
    await until(browser, `document.querySelector(".area")?.textContent.includes("which one is to be found")`);
    assert.deepEqual(await charts(), before);
    await browser.js(`([...document.querySelectorAll(".area button")].find(({ textContent }) => textContent === "Cancel").click(), 1)`);
    await until(browser, `!${is(".area .card-form")}`);
  });

  test(`${name}: a step gets another name and keeps its charts, and an earlier run shows them too`, async () => {
    await changeSteps(served.address, { do: "rename", step: "daily", name: "days" });
    await until(browser, is(card("days")));
    await value("line_chart", 3, "3 November 2026cups30");
    assert.equal((await charts()).find(({ name }) => name === "line_chart")!.cards[0]!.show!.settings["from"], "days");

    await click(browser, tab("History"));
    await until(browser, is(".one-run"));
    await click(browser, ".one-run");
    await until(browser, is(".past-line"));
    await until(browser, is(`${chart("line_chart")} path.part-line`));
    // One can only look at it.
    assert.equal(await browser.js(is(`${chart("line_chart")} .more`)), null);
    await browser.js(`([...document.querySelectorAll(".past-line button")].find(({ textContent }) => textContent === "Back to now").click(), 1)`);
    await until(browser, `!${is(".past-line")}`);
    await changeSteps(served.address, { do: "rename", step: "days", name: "daily" });
    await until(browser, is(card("daily")));
  });

  test(`${name}: a chart that breaks the page breaks only its card, and can be deleted`, async () => {
    // An answer that no board would give.
    await browser.js(`((real) => { window.fetch = async (...asked) => (String(asked[0]).endsWith("/figure") && String(asked[1]?.body).includes("density_plot") ? new Response('{"is":"chart"}', { headers: (await real(...asked)).headers }) : real(...asked)); return 1; })(window.fetch)`);
    const show = { part: "density_plot", settings: { from: "daily", of: "cups" } };
    await browser.js(`(async () => {
      const [start, key] = ${JSON.stringify(served.address)}.split("/#key=");
      const send = (change) => fetch(start + "/api/at/1/charts", { method: "POST", headers: { "Cakrawala-Key": key, "Content-Type": "application/json" }, body: JSON.stringify({ change }) });
      await send({ do: "add", shows: { title: "day_of_all", draw: [], show: ${JSON.stringify(show)} } });
      return 1;
    })()`);
    await until(browser, `${is(chart("day_of_all"))}?.textContent.includes("This is a bug on our side")`);
    assert.equal(await browser.js(`${is(`${chart("line_chart")} path.part-line`)} !== null`), true);
    await act("day_of_all", "Delete");
    await until(browser, is(`${chart("day_of_all")} .acts`));
    // The cards still make room for the new one.
    await still(browser);
    await click(browser, `${chart("day_of_all")} .acts [data-kind=main]`);
    await until(browser, `!${is(chart("day_of_all"))}`);
  });

  test(`${name}: a chart goes away with its file, and nothing else does`, async () => {
    await browser.js(`(${is(chart("histogram"))}.focus(), 1)`);
    await browser.key("Enter");
    await until(browser, is(`${chart("histogram")}[data-chosen]`));
    // With one press it is back, where it was.
    const all = await charts();
    await still(browser);
    /** From another card on, because the board can move as a whole. */
    const place = async () => {
      const [own, daily] = [await boxOf(chart("histogram")), await boxOf(card("daily"))];
      return [own.x - daily.x, own.y - daily.y].map(Math.round);
    };
    const before = await place();
    await act("histogram", "Delete");
    await until(browser, is(`${chart("histogram")} .acts`));
    await click(browser, `${chart("histogram")} .acts [data-kind=main]`);
    await until(browser, `!${is(chart("histogram"))}`);
    const toast = is(".project .part-toast:not([data-empty])");
    await until(browser, `/^Deleted the chart .+\\.Undo$/.test(${toast}?.textContent)`);
    await click(browser, ".part-toast [data-kind=plain]");
    await until(browser, is(chart("histogram")));
    await until(browser, `${toast}?.textContent.endsWith(" is back.")`);
    assert.deepEqual(await charts(), all);
    await still(browser);
    assert.deepEqual(await place(), before);
    for (const name of ["histogram", "line_chart"]) {
      await act(name, "Delete");
      await until(browser, is(`${chart(name)} .acts`));
      await click(browser, `${chart(name)} .acts [data-kind=main]`);
      await until(browser, `!${is(chart(name))}`);
      // The panel stays with the step that fed it.
      assert.equal(await text(browser, ".step h2"), "daily");
    }
    assert.deepEqual(await charts(), []);
    assert.equal((await stateOf(served.address)).steps!.length, 5);
    await click(browser, card("daily"));
    await until(browser, `${is(tab("Result"))}`);
  });

  test(`${name}: SQL that runs inside another step keeps its result while a chart draws it`, async () => {
    const isInside = async (wanted: boolean) => {
      for (let tries = 0; ; tries += 1) {
        const { standing } = (await stateOf(served.address)).steps!.find(({ name }) => name === "weekly")!;
        if ((standing.is === "inside") === wanted && (wanted || standing.is === "up_to_date")) return;
        assert(tries < 100, `never ${wanted}, but ${standing.is}`);
        await nap(100);
      }
    };
    const from = { step: "weekly", result: null };
    const add = (name: string) => changeSteps(served.address, { do: "add_step", name, kind: "sql", from });
    await isInside(false);
    await add("one");
    await isInside(true);
    await pull("weekly");
    await browser.js(`([...document.querySelectorAll(".on-board label")].find(({ textContent }) => textContent === "Chart")?.click(), 1)`);
    await until(browser, is(".new-chart .part-button"));
    assert.match(await text(browser, ".new-chart"), /runs inside other steps, so its columns are not known yet/);
    await click(browser, ".new-chart .part-button[data-kind=main]");
    await until(browser, `${is(`${chart("chart")} .few`)}?.textContent.includes("week")`);
    await isInside(false);
    // One more step behind it leaves the chart alone.
    await add("two");
    await until(browser, is(card("two")));
    await nap(500);
    await isInside(false);
    assert.equal(await browser.js(`${is(`${chart("chart")} .few`)} !== null`), true);

    await act("chart", "Delete");
    await until(browser, is(`${chart("chart")} .acts`));
    await click(browser, `${chart("chart")} .acts [data-kind=main]`);
    await isInside(true);
    for (const step of ["one", "two"]) await changeSteps(served.address, { do: "delete", step });
    await isInside(false);
  });
}
