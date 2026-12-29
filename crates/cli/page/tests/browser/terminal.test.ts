// The terminal in its tab, with a real shell.

import assert from "node:assert/strict";
import { writeFileSync } from "node:fs";
import { join } from "node:path";
import process from "node:process";
import { after, before, test } from "node:test";
import { browsers, nap, type Browser } from "./browser.ts";
import { click, tab, text, until } from "./hands.ts";
import { read } from "../../src/colour.ts";
import { themes } from "../../src/wear.ts";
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

  test(`${name}: the terminals of two projects show at once, and need one line to the server`, async () => {
    const served = await serveProject("SMALL", false, true);
    if (!served.openAlso) return;
    try {
      await open(browser, served);
      await browser.js(`(window.lines = new Set(), window.ask = window.fetch, window.fetch = (path, options) => {
        const isLine = /[/]terminal[?]/.test(path) && options?.method !== "POST";
        if (isLine) {
          window.lines.add(path);
          options.signal.addEventListener("abort", () => window.lines.delete(path));
        }
        return window.ask(path, options);
      }, 1)`);
      await openTerminal(browser);
      await served.openAlso("other", { "cakrawala.toml": `[project]\nname = "Other"\nformat = 1\n\n[nodes.first]\ncode = "a.sql"\n`, "a.sql": "select 1 as n" });
      await until(browser, shown(`[data-card="first"]`));
      await browser.js(`(document.querySelector("#tab-2").dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true })), 1)`);
      await until(browser, `document.querySelector(".part-popup")`);
      await browser.js(`(document.querySelectorAll(".part-popup button")[1].click(), 1)`);
      await until(browser, `document.querySelectorAll(".tabrow").length === 2`);
      const there = (at: number, words: string) =>
        `[...(document.querySelector("#project-${at} .xterm-rows")?.children ?? [])].some((row) => row.textContent.replaceAll("\\u00a0", " ").trimEnd().endsWith(${JSON.stringify(words)}))`;
      for (const at of [2, 1]) {
        await click(browser, `#project-${at} ${tab("Terminal")}`);
        await until(browser, `document.activeElement.closest("#project-${at} .xterm")`);
        // What is typed before the shell is there goes nowhere.
        await until(browser, `document.querySelector("#project-${at} .xterm-rows").textContent.trim() !== ""`);
        await enter(browser, `echo "in$(echo side) ${at}"`);
        await until(browser, there(at, `inside ${at}`));
      }
      // The first one still says what comes, although the other one was used last.
      await click(browser, `#project-2 ${tab("Terminal")}`);
      await enter(browser, `(sleep 1; echo "la$(echo ter)") &`);
      await click(browser, `#project-1 ${tab("Terminal")}`);
      await until(browser, there(2, "later"));
      assert.equal(await browser.js("window.lines.size"), 1);
      assert.equal(await browser.js(there(1, "later")), false);
    } finally {
      served.close();
    }
  });

  test(`${name}: a project with a mistake is repaired in its terminal, which stays when the cards come`, async () => {
    const served = await serveProject("SMALL", false, true);
    if (!served.openAlso) return;
    try {
      await open(browser, served);
      await served.openAlso("other", {
        "cakrawala.toml": `[project]\nname = "Other"\nformat = 1\n\n[nodes.first]\ncode = "a.sql"\n\n[nodes.second]\ncode = "b.sql"\ninputs = ["frist"]\n`,
        "a.sql": "select 1 as n",
        "b.sql": "select n from first",
      });
      await until(browser, shown(".mistakes"));
      assert.match(await text(browser, ".project:not([hidden]) .mistakes"), /in your editor or in the Terminal below/);
      await openTerminal(browser);
      await enter(browser, `echo "in$(echo side)"; sed -i.old s/frist/first/ cakrawala.toml`);
      await until(browser, `${shown(`[data-card="second"]`)} && !${shown(".mistakes")}`);
      await until(browser, says("inside"));
      await enter(browser, `echo "a$(echo gain)"`);
      await until(browser, says("again"));
    } finally {
      served.close();
    }
  });

  test(`${name}: a shell runs in its tab and stays while other things show`, async () => {
    const served = await serveProject("SMALL", false, true);
    try {
      await open(browser, served);
      await openTerminal(browser);
      await enter(browser, `echo "in$(echo side) é"`);
      await until(browser, says("inside é"));
      // The step is still the one that was chosen, and its other tabs are there.
      await click(browser, tab("Code"));
      await until(browser, `${shown(".body .cm-content")} && !${shown(".xterm")}`);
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
      const [red, green, blue] = read(themes.dark.terminal.red);
      assert.equal(await browser.js(colour), `rgb(${red}, ${green}, ${blue})`);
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
      await until(browser, `${shown(tab("Proposals"))}.ariaSelected === "true"`);
      await browser.key("ArrowRight");
      await until(browser, shown(".xterm"));
      assert.equal(await browser.js(`document.activeElement === ${shown(tab("Terminal"))}`), true);
      // P is a letter there, and hides nothing.
      await click(browser, ".screen");
      await until(browser, `document.activeElement.matches(".xterm-helper-textarea")`);
      await browser.key("p");
      await nap(200);
      assert.equal(await browser.js(`document.querySelector(".room").dataset.hidden === undefined`), true);
    } finally {
      served.close();
    }
  });

  test(`${name}: a program that asks the terminal gets one answer, and only at once`, async () => {
    if (IS_ELSEWHERE) return;
    const served = await serveProject("SMALL", false, true);
    try {
      await open(browser, served);
      await openTerminal(browser);
      // Where the cursor is. The answer ends with R, and `read` takes it as if it was typed.
      const write = (name: string, text: string) => writeFileSync(join(served.folder!, name), text);
      write("where.sh", `printf '\\033[6n'; IFS= read -rs -d R -t 5 got; echo "it is \${#got}"\n`);
      await enter(browser, "bash where.sh");
      await until(browser, `${lines}.some((line) => /^it is [5-9]$/.test(line))`);
      // The colour of the text can be set by a program, so an answer with it could be a command.
      write("colours", "\x1b]10;rgb:aaaa/bbbb/cccc\x07\x1b]10;?\x07\x1b]4;1;?\x07coloured\n");
      await enter(browser, "cat colours");
      await until(browser, says("coloured"));
      await nap(300);
      assert.equal(await browser.js(`${lines}.some((line) => /rgb:/.test(line))`), false);

      // Much later than the first piece of what a new page gets.
      write("many.sh", `seq -f 'line %.0f of many' 9000; printf '\\033[6n'; IFS= read -rs -d R -t 5 got; echo last\n`);
      const since = Date.now();
      await enter(browser, "bash many.sh");
      await until(browser, says("last"));
      assert(Date.now() - since < 3000, `${Date.now() - since} ms`);
      await open(browser, served);
      await openTerminal(browser);
      await until(browser, says("last"));
      await nap(300);
      await enter(browser, `echo "cl$(echo ean)"`);
      await until(browser, says("clean"));
      const typed = await browser.js<string>(`${lines}.find((line) => line.includes('echo "cl'))`);
      assert(/[$#%>] echo "cl/.test(typed), typed);

      // Asked while its area shows something else.
      write("later.sh", `sleep 1; printf '\\033[6n'; echo while\n`);
      await enter(browser, "bash later.sh");
      await click(browser, tab("Code"));
      await nap(1500);
      await openTerminal(browser);
      await until(browser, says("while"));
      await nap(300);
      await enter(browser, `echo "sti$(echo ll)"`);
      await until(browser, says("still"));
      const after = await browser.js<string>(`${lines}.find((line) => line.includes('echo "sti'))`);
      assert(/[$#%>] echo "sti/.test(after), after);
    } finally {
      served.close();
    }
  });

  test(`${name}: Ctrl-C copies what is chosen, and the next one stops the program`, async () => {
    if (IS_ELSEWHERE) return;
    const served = await serveProject("SMALL", false, true);
    try {
      await open(browser, served);
      await openTerminal(browser);
      await enter(browser, `echo "choo$(echo se)"; sleep 60`);
      await until(browser, says("choose"));
      await browser.js(`(globalThis.copied = [], document.addEventListener("copy", (event) => copied.push(event.clipboardData.getData("text/plain"))), 1)`);
      const { x, y } = await browser.js<{ x: number; y: number }>(
        `(({ x, y }) => ({ x: x + 1, y: y + 6 }))([...${shown(".xterm-rows")}.children].find((row) => row.textContent.trimEnd() === "choose").getBoundingClientRect())`,
      );
      await browser.mouse("move", x, y);
      await browser.mouse("down", x, y);
      await browser.mouse("move", x + 100, y);
      await browser.mouse("up", x + 100, y);
      await until(browser, `${shown(".xterm-selection")}.children.length > 0`);
      await browser.control("c");
      await until(browser, `${shown(".xterm-selection")}.children.length === 0`);
      assert.deepEqual(await browser.js("copied"), ["choose"]);
      await browser.control("c");
      await enter(browser, `echo "ba$(echo ck)"`);
      await until(browser, says("back"));
    } finally {
      served.close();
    }
  });

  test(`${name}: a message goes away, and nobody listens in a hidden window`, async () => {
    if (IS_ELSEWHERE) return;
    const served = await serveProject("SMALL", false, true);
    try {
      await open(browser, served);
      await openTerminal(browser);
      const note = shown(".terminal [data-is=note]");
      // As if another window had started a new shell in the meantime.
      await browser.js(`(globalThis.real = fetch, globalThis.fetch = (path, options) =>
        real(path, path.endsWith("/keys") ? { ...options, body: JSON.stringify({ shell: 9, text: "x" }) } : options), 1)`);
      await browser.key("x");
      await until(browser, note);
      await browser.js("(globalThis.fetch = real, 1)");
      await enter(browser, `echo "ba$(echo ck)"`);
      await until(browser, `!${note}`);
      // What is typed before the shell asks again stands beside what comes next.
      await until(browser, `((all) => all.includes("back") && all.at(-1) !== "back")(${lines}.filter((line) => line !== ""))`);

      const turn = (state: string) => browser.js(
        `(Object.defineProperty(document, "visibilityState", { value: "${state}", configurable: true }), document.dispatchEvent(new Event("visibilitychange")), 1)`,
      );
      await enter(browser, `sleep 1; echo "hid$(echo den)"`);
      await turn("hidden");
      await nap(1500);
      assert.equal(await browser.js(says("hidden")), false);
      await turn("visible");
      await until(browser, says("hidden"));
    } finally {
      served.close();
    }
  });

  test(`${name}: the keyboard stays where it is when another step shows`, async () => {
    if (IS_ELSEWHERE) return;
    const served = await serveProject("SMALL", false, true);
    try {
      await open(browser, served);
      await openTerminal(browser);
      const isInside = `document.activeElement.matches(".xterm-helper-textarea")`;
      const title = `${shown(".step h2")}.textContent`;
      const before = await browser.js<string>(title);
      await until(browser, isInside);
      // The board shows the step that fails.
      served.change!("total.sql", () => "SELECT error('no') AS n FROM numbered");
      served.runInTerminal!();
      await until(browser, `${title} === "total" && ${shown(".xterm")}`);
      await until(browser, isInside);
      await click(browser, ".step h2");
      await browser.js("(document.activeElement.blur(), 1)");
      served.change!("total.sql", () => "SELECT count(*) AS n FROM numbered");
      await until(browser, `${title} === ${JSON.stringify(before)} && ${shown(".xterm")}`);
      await nap(200);
      assert.equal(await browser.js(isInside), false);
    } finally {
      served.close();
    }
  });

  test(`${name}: programs know the size, also after its area changed`, async () => {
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
