// The terminal in the panel, with a real shell.

import assert from "node:assert/strict";
import process from "node:process";
import { after, before, test } from "node:test";
import { browsers, nap, type Browser } from "./browser.ts";
import { click, tab, text, until } from "./hands.ts";
import { putBack, serveProject, type Served } from "./project.ts";

const IS_ELSEWHERE = process.env["BOARD_TERMINAL"] !== undefined;

const shown = (what: string) => `document.querySelector(${JSON.stringify(`.project:not([hidden]) ${what}`)})`;
/** What the screen says, without the spaces at the end of each line. */
const lines = `[...(${shown(".xterm-rows")}?.children ?? [])].map((row) => row.textContent.replaceAll("\\u00a0", " ").trimEnd())`;
const says = (words: string) => `${lines}.includes(${JSON.stringify(words)})`;

const open = async (browser: Browser, served: Served) => {
  await putBack(served.address);
  await browser.open("about:blank", 1440, 900);
  await browser.open(served.address, 1440, 900);
  await until(browser, shown("[data-card]"));
  // Without this kind of picture, it draws with elements, and those can be read here.
  await browser.js(`(HTMLCanvasElement.prototype.getContext = () => null, 1)`);
};
const openTerminal = async (browser: Browser) => {
  await click(browser, `.project:not([hidden]) ${tab("Terminal")}`);
  await until(browser, `${lines}.some((line) => line !== "")`);
};
/** Types a line and presses Enter. */
const enter = async (browser: Browser, words: string) => {
  await until(browser, `document.activeElement.matches(".xterm-helper-textarea")`);
  for (const letter of words) await browser.key(letter);
  await browser.key("Enter");
};

for (const { name, start } of browsers) {
  let browser: Browser;
  before(async () => {
    browser = await start();
  });
  after(() => browser.close());

  test(`${name}: the terminal is off until the user starts the board with it`, async () => {
    const served = await serveProject("SMALL");
    try {
      await open(browser, served);
      await click(browser, tab("Terminal"));
      await until(browser, shown(".terminal .off"));
      assert((await text(browser, ".terminal .off")).includes("cakrawala board --terminal"));
      assert.equal(await browser.js(`${shown(".xterm")} === null`), true);
    } finally {
      served.close();
    }
  });

  test(`${name}: a shell runs in the panel and stays while other things show`, async () => {
    const served = await serveProject("SMALL", false, true);
    try {
      await open(browser, served);
      await openTerminal(browser);
      await enter(browser, `echo "in$(echo side) é"`);
      await until(browser, says("inside é"));
      // The step is still the one that was chosen, and its other tabs are there.
      await click(browser, tab("Code"));
      await until(browser, `${shown(".body pre")} && !${shown(".xterm")}`);
      await openTerminal(browser);
      await until(browser, says("inside é"));
      await enter(browser, `echo "a$(echo gain)"`);
      await until(browser, says("again"));
      assert.equal(await browser.js(`${lines}.filter((line) => line === "inside é").length`), 1);

      // Clicking a card shows that card.
      await click(browser, `[data-card="total"]`);
      await until(browser, `${shown(".step h2")}.textContent === "total" && !${shown(".xterm")}`);

      // The colours come through, although the page allows no styles of others.
      await openTerminal(browser);
      await enter(browser, `printf '\\033[31mr%sd\\033[0m\\n' e`);
      await until(browser, says("red"));
      const colour = `getComputedStyle([...${shown(".xterm-rows")}.querySelectorAll("span")].find((part) => part.textContent === "red")).color`;
      assert.equal(await browser.js(colour), "rgb(229, 85, 79)");
      assert.equal(await browser.js(`document.documentElement.scrollHeight - innerHeight`), 0);

      // A new page gets what was said before, and the shell gets nothing that nobody typed.
      await open(browser, served);
      await openTerminal(browser);
      await until(browser, `${says("inside é")} && ${says("red")}`);
      await enter(browser, `echo "cl$(echo ean)"`);
      await until(browser, says("clean"));
      assert.equal(await browser.js(`${lines}.some((line) => /not found/.test(line))`), false);

      // The keyboard gets out of it.
      await browser.key("F6");
      await until(browser, `document.activeElement === ${shown(tab("Terminal"))}`);
      await browser.key("ArrowLeft");
      await until(browser, `${shown(tab("Why"))}.ariaSelected === "true"`);
      await browser.key("ArrowRight");
      await until(browser, shown(".xterm"));
      assert.equal(await browser.js(`document.activeElement === ${shown(tab("Terminal"))}`), true);
      // P is a letter there, and does not hide the panel.
      await click(browser, ".screen");
      await until(browser, `document.activeElement.matches(".xterm-helper-textarea")`);
      await browser.key("p");
      await nap(200);
      assert.equal(await browser.js(`document.querySelector(".room").dataset.hidden === undefined`), true);
    } finally {
      served.close();
    }
  });

  test(`${name}: programs know the size, also after the panel changed`, async () => {
    if (IS_ELSEWHERE) return;
    const served = await serveProject("SMALL", false, true);
    try {
      await open(browser, served);
      await openTerminal(browser);
      const size = async (time: string) => {
        await enter(browser, `echo ${time} $(stty size)`);
        const line = `${lines}.find((line) => /^${time} \\d+ \\d+$/.test(line))`;
        await until(browser, line);
        const [, rows, columns] = (await browser.js<string>(line)).split(" ").map(Number);
        const drawn = await browser.js<number>(`${shown(".xterm-rows")}.children.length`);
        assert.equal(rows, drawn);
        return { rows: rows!, columns: columns! };
      };
      const before = await size("before");
      assert(before.columns > 100, JSON.stringify(before));
      await click(browser, `[aria-label="Move to the right"]`);
      await nap(500);
      await click(browser, ".screen");
      const after = await size("after");
      assert(after.columns < before.columns && after.rows > before.rows, JSON.stringify({ before, after }));
    } finally {
      served.close();
    }
  });

  test(`${name}: each project has its own shell, and a new one starts after exit`, async () => {
    if (IS_ELSEWHERE) return;
    const served = await serveProject("SMALL", false, true);
    try {
      await open(browser, served);
      await openTerminal(browser);
      await enter(browser, `echo "fi$(echo rst)"`);
      await until(browser, says("first"));
      await served.openAlso!("other", {
        "cakrawala.toml": `[project]\nname = "Other"\nformat = 1\n\n[nodes.a]\ncode = "a.sql"\n`,
        "a.sql": "SELECT 1 AS n",
      });
      await until(browser, `${shown(`[data-card="a"]`)}`);
      await openTerminal(browser);
      await enter(browser, "ls");
      await until(browser, `${lines}.some((line) => line.includes("a.sql") && !line.includes("numbered"))`);
      assert.equal(await browser.js(says("first")), false);
      await enter(browser, "exit");
      await until(browser, says("The shell has ended. Press Enter to start a new one."));
      await browser.key("Enter");
      await until(browser, `!${says("The shell has ended. Press Enter to start a new one.")}`);
      await enter(browser, `echo "ne$(echo xt)"`);
      await until(browser, says("next"));
      await click(browser, `[role=tab][id="tab-1"]`);
      await until(browser, says("first"));
    } finally {
      served.close();
    }
  });
}
