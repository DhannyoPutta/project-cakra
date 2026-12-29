// Running, stopping and the questions before it, in real browsers on the real program.

import assert from "node:assert/strict";
import process from "node:process";
import { after, before, test } from "node:test";
import { browsers, nap, type Browser } from "./browser.ts";
import { click, text, until } from "./hands.ts";
import { serveProject, type Served } from "./project.ts";

/** The button with these words. */
const button = (words: string) =>
  `[...document.querySelectorAll("button")].find((one) => one.textContent === "${words}")`;
const buttons = (browser: Browser, where: string) =>
  browser.js<string[]>(
    `[...document.querySelectorAll("${where} button")].map((one) => one.textContent)`,
  );
const foot = (card: string) => `[data-card="${card}"] .foot > span`;

/** Clicks on a button with the mouse, once it is there. */
async function press(browser: Browser, words: string) {
  await until(browser, `${button(words)} && !${button(words)}.matches(":disabled, [aria-disabled=true]")`, words);
  await browser.js(`(document.querySelector("[data-press]")?.removeAttribute("data-press"),
    ${button(words)}.dataset.press = 1)`);
  await click(browser, "[data-press]");
}

async function open(browser: Browser, served: Served) {
  await browser.open("about:blank", 1440, 900);
  await browser.open(served.address, 1440, 900);
  try {
    await until(browser, `document.querySelectorAll("[data-card]").length === 3`);
  } catch (error) {
    const seen = await browser.js<string>("location.href + document.body.innerText.slice(0, 300)");
    throw new Error(`the project does not show: ${seen}`, { cause: error });
  }
}

const stands = (browser: Browser, card: string, how: string) =>
  until(
    browser,
    `document.querySelector(${JSON.stringify(foot(card))})?.textContent.startsWith("${how}")`,
    `${card}: ${how}`,
  );

const CHOICE = `[project]
name = "asking"
format = 1

[nodes.ask]
code = "ask.sql"
gives = "choice"

[nodes.one]
code = "one.sql"
after = ["ask.yes"]

[nodes.two]
code = "two.sql"
after = ["ask.no"]

[nodes.pick]
code = "pick.sql"
inputs = { t = ["one", "two"] }
`;

for (const { name, start } of browsers) {
  let browser: Browser;
  before(async () => {
    browser = await start();
  });
  after(() => browser.close());

  test(`${name}: the line of weights has the colours of the grades and names the heaviest`, async () => {
    const served = await serveProject("HEAVY");
    try {
      await open(browser, served);
      const colour = (where: string, of: string) =>
        browser.js<string>(`getComputedStyle(document.querySelector('${where}')).${of}`);
      const seen = new Set<string>();
      for (const card of ["daily", "report", "pairs"]) {
        const grade = await colour(`[data-card="${card}"] .grade`, "color");
        const mark = `.bands i[title^="${card}:"]`;
        assert.equal(await colour(mark, "backgroundColor"), grade, card);
        // One that is only guessed is hollow, with the same colour around it.
        await browser.js(`document.querySelector('${mark}').dataset.guess = "true"`);
        assert.notEqual(await colour(mark, "backgroundColor"), grade, card);
        assert.equal(await colour(mark, "borderTopColor"), grade, card);
        seen.add(grade);
      }
      assert(seen.size > 1, "all of one grade say nothing about the colours");
      assert.equal(await text(browser, ".heaviest"), "pairs ▲");
      assert.equal(await text(browser, `[data-card="pairs"] .grade`), "▲ Extreme");
      assert.equal(await browser.js(`[...document.querySelectorAll(".grade")].filter((one) =>
        one.textContent.includes("▲")).length`), 1);
      // The name ends under the mark, inside its panel, and covers nothing.
      const [word, mark, panel] = await browser.js<DOMRect[]>(`[".heaviest span", '.bands i[title^="pairs:"]', ".panel"]
        .map((where) => document.querySelector(where).getBoundingClientRect().toJSON())`);
      assert(Math.abs(word!.right - mark!.right) <= 4, JSON.stringify([word, mark]));
      assert(word!.top >= mark!.bottom && word!.right <= panel!.right && word!.bottom <= panel!.bottom);

      // A box in a line of words keeps away from them.
      const gaps = (line: string) => browser.js<number[]>(`(() => {
        const [line, tag] = ["${line}", "${line} .part-tag"].map((one) => document.querySelector(one));
        const all = document.createTreeWalker(line, NodeFilter.SHOW_TEXT);
        const [words, box] = [document.createRange(), tag.getBoundingClientRect()];
        let left = -Infinity;
        for (let one = all.nextNode(); one && !tag.contains(one); one = all.nextNode()) {
          if (one.data.trim() === "") continue;
          words.setStart(one, 0);
          words.setEnd(one, one.data.trimEnd().length);
          left = words.getBoundingClientRect().right;
        }
        return [box.left - left];
      })()`);
      await click(browser, `[data-card="daily"]`);
      await until(browser, `document.querySelector(".about .part-tag")`);
      for (const line of [".overall", ".about"]) for (const gap of await gaps(line)) assert(Math.abs(gap - 8) < 1, `${line}: ${gap}`);
    } finally {
      served.close();
    }
  });

  test(`${name}: nothing runs before the yes, and then it runs`, async () => {
    const served = await serveProject("ASKING");
    try {
      await open(browser, served);
      await press(browser, "Run 3 steps");
      await until(browser, `document.querySelector(".ask .wants")`);
      assert((await text(browser, ".ask .wants")).includes("slow.sh"));
      assert.deepEqual(await buttons(browser, ".ask"), ["Allow", "Do not allow"]);

      // Enter by accident is no yes. Escape is a no, and one is back where one was.
      await browser.key("Enter");
      await nap(300);
      assert(await browser.js(`document.querySelector(".ask") !== null`));
      await browser.key("Escape");
      await until(browser, `document.querySelector(".ask") === null`);
      assert.equal(await text(browser, `.side [role="status"]`), "Nothing ran.");
      assert.equal(await browser.js("document.activeElement.textContent"), "Run 3 steps");
      await stands(browser, "quick", "not run yet");

      // From the panel of a card. What it needs runs too, and the rest does not.
      await click(browser, `[data-card="last"]`);
      await press(browser, "Run last and what it needs");
      await until(browser, `document.querySelector(".ask .wants")`);
      if (served.change) {
        const run = `run = ["bash", "slow.sh"]`;
        await until(browser, `document.querySelector(".ask [data-kind=main]").ariaDisabled !== "true"`);
        // Nobody said yes yet.
        served.change("cakrawala.toml", (text) => text.replace(run, `${run}\nallow = ["network"]`));
        await until(browser, `document.querySelector(".ask .wants")?.textContent.includes("uses the network")`);
        assert((await text(browser, ".ask")).startsWith("The project changed and now asks for something else."));
        // The next yes has to come before the board looks at the project again.
        await until(browser, `document.querySelector(".ask [data-kind=main]").ariaDisabled !== "true"`);
        served.change("cakrawala.toml", (text) => text.replace(run, `run = ["bash", "slow.sh", "now"]`));
        await press(browser, "Allow");
        // That yes was for another question.
        await until(browser, `document.querySelector(".ask").textContent.startsWith("The project changed just before your yes, so nothing ran.")`);
        await until(browser, `document.querySelector(".ask .wants")?.textContent.includes("slow.sh now")`);
        assert((await text(browser, ".ask")).startsWith("The project changed just before your yes, so nothing ran."));
        // The second half of a double click must not say yes to what nobody has read.
        await click(browser, ".ask [data-kind=main]");
        assert((await text(browser, ".ask .wants")).includes("uses the network"));
        await nap(700);
        await stands(browser, "slow", "not run yet");
      }
      await press(browser, "Allow");
      // The program counts, so there is a percentage.
      await until(browser, `/\\d+% \\d+\\.\\d s/.test(document.querySelector('${foot("slow")}').textContent)`);
      assert.equal(await browser.js(`${button("Running")}.ariaDisabled`), "true");
      // Whoever uses the keyboard is still in the panel.
      assert.equal(await browser.js(`document.activeElement.className`), "body");
      await stands(browser, "last", "needs slow");
      // The place of its result says how far it is.
      await click(browser, `[data-card="slow"]`);
      await until(browser, `+document.querySelector(".body [role=progressbar]")?.ariaValueNow > 0`);

      // Closing the page stops nothing, and another one shows it.
      await open(browser, served);
      assert((await text(browser, foot("slow"))).includes("%"));
      await stands(browser, "last", "✓");
      await stands(browser, "slow", "✓");
      await until(browser, `${button("Run 1 step")}`);
      await stands(browser, "quick", "not run yet");
      await press(browser, "Run 1 step");
      await until(browser, `${button("Up to date")}?.ariaDisabled === "true"`);
      await stands(browser, "quick", "✓");
    } finally {
      served.close();
    }
  });

  test(`${name}: a click on Run is not lost when the project just began to need a yes`, async () => {
    const served = await serveProject("HEAVY");
    try {
      // Nobody can change the files of one that is served elsewhere.
      if (!served.change) return;
      await open(browser, served);
      // The answer to the click is there before the page hears of the question.
      await browser.js(`(() => {
        const { prototype } = ReadableStreamDefaultReader;
        const read = prototype.read;
        prototype.read = async function () {
          const part = await read.call(this);
          await new Promise((done) => setTimeout(done, 700));
          return part;
        };
        return 1;
      })()`);
      served.change("more.sh", () => "echo more\n");
      served.change("cakrawala.toml", (text) => `${text}
[nodes.more]
run = ["bash", "more.sh"]
gives = "txt"
`);
      await press(browser, "Run 3 steps");
      await until(browser, `document.querySelector(".ask .wants")`);
      assert((await text(browser, ".ask .wants")).includes("more.sh"));
      assert(!(await text(browser, ".ask")).includes("The project changed"), "it is the first question");
    } finally {
      served.close();
    }
  });

  test(`${name}: light SQL runs by itself, until the switch is off`, async () => {
    if (process.env.BOARD_SMALL) return;
    const served = await serveProject("SMALL", true);
    try {
      await browser.open("about:blank", 1440, 900);
      await browser.open(served.address, 1440, 900);
      // Nobody clicked on anything.
      await stands(browser, "total", "✓");
      const value = (card: string) => `document.querySelector('[data-card="${card}"] .look')?.textContent`;
      await until(browser, `${value("total")} === "1345"`);
      served.change!("total.sql", () => "select sum(cups) * 2 as cups from numbered\n");
      await until(browser, `${value("total")} === "2690"`);

      // With the keyboard.
      const box = `document.querySelector(".side input")`;
      assert.equal(await browser.js(`${box}.labels[0].textContent`), "Run light SQL automatically");
      await browser.js(`${box}.focus() ?? 1`);
      await browser.key(" ");
      await until(browser, `!${box}.checked`);
      served.change!("total.sql", () => "select sum(cups) * 3 as cups from numbered\n");
      await until(browser, `${button("Run 1 step")}`);
      await nap(1500);
      assert(await browser.js(`Boolean(${button("Run 1 step")})`));
      // Loading the page again changes nothing.
      await browser.open("about:blank", 1440, 900);
      await browser.open(served.address, 1440, 900);
      await until(browser, `${box}?.checked === false`);
      await click(browser, ".side input");
      await until(browser, `${value("total")} === "4035"`);
      assert.equal(await browser.js(`${box}.checked`), true);
    } finally {
      served.close();
    }
  });

  test(`${name}: a picture that did not come is asked for again`, async () => {
    const served = await serveProject("ASKING");
    try {
      if (!served.change) return;
      await open(browser, served);
      await browser.js(`(() => {
        const ask = window.fetch;
        window.failed = 0;
        window.fetch = (path, options) => {
          if (!String(path).includes("/draw/file") || window.isWhole) return ask(path, options);
          window.failed += 1;
          return Promise.reject(new TypeError("the connection broke"));
        };
        return 1;
      })()`);
      served.change("draw.sh", () => `echo '<svg xmlns="http://www.w3.org/2000/svg" width="9" height="9"/>'\n`);
      served.change("cakrawala.toml", (text) => `${text}
[nodes.draw]
run = ["bash", "draw.sh"]
gives = "svg"
`);
      await until(browser, `document.querySelector('[data-card="draw"]')`);
      await click(browser, `[data-card="draw"]`);
      await press(browser, "Run draw");
      await press(browser, "Allow");
      await stands(browser, "draw", "✓");
      // For the card and for the panel.
      await until(browser, "window.failed > 1");
      await nap(300);
      await browser.js("window.isWhole = true");
      // Anything new about the project is a reason to try again.
      served.change("quick.sql", () => "select 2 as n\n");
      await until(browser, `document.querySelector('[data-card="draw"] img')`);
    } finally {
      served.close();
    }
  });

  test(`${name}: what is old, wrong, paused or runs elsewhere is said`, async () => {
    const served = await serveProject("ASKING", true);
    try {
      // It needs its files and a terminal.
      if (!served.change || !served.runInTerminal) return;
      await open(browser, served);
      const side = (words: string) => `document.querySelector(".side").textContent.includes(${JSON.stringify(words)})`;
      const body = (words: string) => `document.querySelector(".body")?.textContent.includes(${JSON.stringify(words)})`;
      // Light SQL would run, but the programs next to it need a yes first.
      await until(browser, side("Paused: allow this project first."));
      await press(browser, "Run 3 steps");
      await press(browser, "Allow");
      await stands(browser, "last", "✓");
      assert.equal(await browser.js(side("Paused")), false);

      // A result from before a change stays, and says so.
      await click(browser, `[data-card="last"]`);
      await until(browser, body("slow"));
      served.change("last.sh", () => "echo changed; cat $1\n");
      await until(browser, body("Out of date. This result is from before your last change."));
      await until(browser, `document.querySelector(".body .old")?.textContent.includes("slow")`);
      assert.match(await text(browser, ".say"), / 1 step is out of date\. The weight of last is known once it has run\./);
      assert.doesNotMatch(await text(browser, ".say"), /Unknown/);

      // The same step is not started twice.
      served.change("slow.sh", () => "sleep 60\n");
      await until(browser, `${button("Run 2 steps")}`);
      const stop = served.runInTerminal();
      try {
        await stands(browser, "slow", "may be running");
        await stands(browser, "last", "last.sh");
        assert.equal(await browser.js(`${button("Running")}.ariaDisabled`), "true");
        assert(await browser.js(side("A run is in progress in a terminal. Stop it there with Ctrl-C.")));
        assert.equal(await browser.js(`${button("Run last and what it needs")} === undefined`), true);
      } finally {
        stop();
      }
      // It can stop so early that nothing had started.
      await until(browser, `${button("Run 2 steps")}`);
      await until(browser, `!document.querySelector('[data-card="slow"]').textContent.includes("may be")`);

      // A mistake in SQL stands on its card, and all of it in the panel.
      served.change("quick.sql", () => "select nn from range(3)\n");
      await stands(browser, "quick", "no column called nn");
      assert.equal(await text(browser, `[data-card="quick"] .grade`), "Mistake");
      await click(browser, `[data-card="quick"]`);
      await until(browser, body("quick.sql:1"));
      assert.equal(await browser.js(`document.querySelector('[data-card="quick"]').dataset.failed`), "true");
      // The line at the top is short.
      assert.match(await text(browser, ".say"), /Mistake in quick: no column called nn\./);
      assert.doesNotMatch(await text(browser, ".say"), /Binder|range/);

      // It is there too if the step has a result, because only the other way is wrong.
      served.change("ask.sql", () => "select true as yes\n");
      served.change("one.sql", () => "select 1 as n\n");
      served.change("two.sql", () => "select 2 as m\n");
      served.change("pick.sql", () => "select n from t\n");
      served.change("cakrawala.toml", () => CHOICE);
      await until(browser, `document.querySelector('[data-card="pick"]')`);
      await click(browser, `[data-card="pick"]`);
      served.runInTerminal();
      await stands(browser, "pick", "no column called n");
      await until(browser, `document.querySelector(".body table")`);
      assert(await browser.js(body("pick.sql:1")));

      // Output has all of the last failure, and only once.
      served.change("cakrawala.toml", () => `[project]\nname = "one"\nformat = 1\n[nodes.quick]\ncode = "quick.sql"\n`);
      await until(browser, `document.querySelectorAll("[data-card]").length === 1`);
      await press(browser, "Run 1 step");
      await stands(browser, "quick", "no column called nn");
      await browser.js(`document.querySelector('[role="tab"][id$="Output"]').click() ?? 1`);
      await until(browser, body("Referenced column"));
      await nap(300);
      assert.equal((await text(browser, ".body")).split("Referenced column").length, 2);
    } finally {
      served.close();
    }
  });

  test(`${name}: a very heavy step is asked about, and can be stopped`, async () => {
    const served = await serveProject("HEAVY");
    try {
      await open(browser, served);
      await press(browser, "Run 3 steps");
      const all = ["Run only the rest", "Run pairs too", "Run nothing"];
      await until(browser, `document.querySelectorAll(".ask button").length === 3`);
      assert.deepEqual(await buttons(browser, ".ask"), all);
      assert((await text(browser, ".ask pre")).startsWith("pairs is extreme"));
      await press(browser, "Run nothing");
      await until(browser, `document.querySelector(".ask") === null`);
      await stands(browser, "daily", "not run yet");

      // Asked again, it asks again.
      await press(browser, "Run 3 steps");
      await press(browser, "Run only the rest");
      await stands(browser, "daily", "✓");
      await stands(browser, "pairs", "not run");
      await stands(browser, "report", "skipped");

      await click(browser, `[data-card="pairs"]`);
      await press(browser, "Run pairs");
      await until(browser, `document.querySelectorAll(".ask button").length === 2`);
      assert.deepEqual(await buttons(browser, ".ask"), ["Run nothing", "Run pairs"]);
      await press(browser, "Run pairs");
      await stands(browser, "pairs", "⠋");
      await press(browser, "Stop");
      await stands(browser, "pairs", "was stopped");
      assert.equal(await browser.js(`${button("Stop")} === undefined`), true);
      assert.equal(await browser.js("document.activeElement.textContent"), "Run 2 steps");
    } finally {
      served.close();
    }
  });
}
