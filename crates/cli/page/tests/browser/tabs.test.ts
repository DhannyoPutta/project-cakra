// Several projects in one window.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { after, before, test } from "node:test";
import { browsers, nap, type Browser } from "./browser.ts";
import { click, refusing, still, tab, text, until } from "./hands.ts";
import { codeOf, HOSTILE, serveProject, writeCode, writeStory } from "./project.ts";

const project = (name: string, sql: string) => ({
  "cakrawala.toml": `[project]\nname = "${name}"\nformat = 1\n\n[nodes.first]\ncode = "a.sql"\nsave = true\n\n[nodes.second]\ncode = "b.sql"\ninputs = ["first"]\nsave = true\n`,
  "a.sql": sql,
  "b.sql": "SELECT * FROM first",
});

/** What the row of tabs says. */
const tabs = (browser: Browser) =>
  browser.js<string[]>(`[...document.querySelectorAll(".project-tab")].map((tab) => tab.innerText.replace(/\\s+/g, " ").trim())`);
const on = `document.querySelector(".project-tab[data-on] .project-name")?.textContent`;
/** Only one of them shows. */
const shown = (what: string) => `document.querySelector(${JSON.stringify(`.project:not([hidden]) ${what}`)})`;
const tabOf = (name: string) => `[role=tab][id="tab-${name}"]`;

async function assertInside(browser: Browser, where: string, width: number) {
  const box = await browser.js<{ left: number; right: number }>(
    `(({ left, right }) => ({ left, right }))(document.querySelector("${where}").getBoundingClientRect())`,
  );
  assert(box.left >= 0 && box.right <= width, JSON.stringify(box));
}

for (const { name, start } of browsers) {
  let browser: Browser;
  before(async () => {
    browser = await start();
  });
  after(() => browser.close());

  const open = async (address: string) => {
    await browser.open("about:blank", 1440, 900);
    await browser.open(address, 1440, 900);
    await until(browser, shown("[data-card]"));
  };

  test(`${name}: a project from a second terminal is a tab, and each stays as it was left`, async () => {
    const served = await serveProject("SMALL");
    if (!served.openAlso) return;
    try {
      await open(served.address);
      assert.deepEqual(await tabs(browser), ["<b>small</b>"]);
      await click(browser, `[data-card="numbered"]`);
      await click(browser, tab("Code"));
      await until(browser, `${shown(".body .cm-content")}?.textContent.includes("numbered") || ${shown(".body .cm-content")}`);
      await served.openAlso("other", project("Other", "SELECT 'mine' AS n"));
      // The page goes there by itself.
      await until(browser, `${on} === "Other" && ${shown(`[data-card="first"]`)}`);
      assert.deepEqual(await tabs(browser), ["<b>small</b>", "Other"]);
      assert.equal(await browser.js(`document.querySelectorAll(".project:not([hidden])").length`), 1);
      await click(browser, `.project:not([hidden]) [data-card="first"]`);
      await click(browser, `.project:not([hidden]) ${tab("Code")}`);
      await until(browser, `${shown(".body .cm-content")}?.textContent.includes("mine")`);

      await click(browser, tabOf("1"));
      await until(browser, `${on} === "<b>small</b>"`);
      assert.equal(await browser.js(`${shown(".step h2")}.textContent`), "numbered");
      assert.equal(await browser.js(`${shown(tab("Code"))}.ariaSelected`), "true");
      // Still what is in its own files.
      assert(!(await browser.js<string>(`${shown(".body")}.textContent`)).includes("mine"));
      // It hears its own news again.
      served.change!("numbered.sql", (text) => `${text}-- changed here\n`);
      await until(browser, `${shown(".body .cm-content")}?.textContent.includes("changed here")`);

      // With the keyboard to the next one, and a new load stays there.
      await browser.js(`(document.querySelector('${tabOf("1")}').focus(), 1)`);
      await browser.key("ArrowRight");
      await until(browser, `${on} === "Other"`);
      assert.equal(await browser.js("document.activeElement.id"), "tab-2");
      await browser.key("ArrowRight");
      await until(browser, `${on} === "<b>small</b>"`);
      await open(served.address);
      await until(browser, `${on} === "<b>small</b>" && ${shown("[data-card]")}`);
      assert.equal(await browser.js(`document.querySelectorAll("from-project, [onerror]").length`), 0);
      assert.equal(await browser.js(`document.documentElement.scrollHeight - innerHeight`), 0);
    } finally {
      served.close();
    }
  });

  test(`${name}: a tab says what goes on, and can be closed and opened again`, async () => {
    const served = await serveProject("SMALL");
    if (!served.openAlso) return;
    try {
      await open(served.address);
      const folder = await served.openAlso("other", project("Other", "SELECT error('no') AS n"));
      await until(browser, `${on} === "Other" && ${shown(`[data-card="first"]`)}`);
      // Light SQL runs by itself, and the tab says how it went, also when another one shows.
      await click(browser, tabOf("1"));
      await until(browser, `document.querySelector('${tabOf("2")}').textContent === "Otherfailed"`);

      await click(browser, `[aria-label="Close Other"]`);
      await until(browser, `document.querySelectorAll(".project-tab").length === 1`);
      assert.equal(await browser.js(on), "<b>small</b>");
      await click(browser, `[aria-label="Open another project"]`);
      await until(browser, `document.querySelector(".part-popup button")`);
      assert.equal(await text(browser, ".part-popup button"), `Other${folder}`);
      await assertInside(browser, ".part-popup", 1440);
      await browser.key("Escape");
      await until(browser, `document.querySelector(".part-popup") === null`);
      assert.equal(await browser.js("document.activeElement.getAttribute('aria-label')"), "Open another project");
      // Also from the + itself, where the keyboard can be while the menu is open.
      await click(browser, `[aria-label="Open another project"]`);
      await until(browser, `document.querySelector(".part-popup button")`);
      await browser.js(`(document.querySelector('[aria-label="Open another project"]').focus(), 1)`);
      await browser.key("Escape");
      await until(browser, `document.querySelector(".part-popup") === null`);
      await click(browser, `[aria-label="Open another project"]`);
      await until(browser, `document.querySelector(".part-popup button")`);
      await click(browser, ".part-popup button");
      await until(browser, `${on} === "Other" && ${shown(`[data-card="first"]`)}`);

      // Without any, the + is still there.
      await click(browser, `.project-tab[data-on] .part-button`);
      await until(browser, `${on} === "<b>small</b>"`);
      await click(browser, `.project-tab[data-on] .part-button`);
      await until(browser, `document.querySelector(".board").textContent.includes("No project is open")`);
      await click(browser, `[aria-label="Open another project"]`);
      await until(browser, `document.querySelectorAll(".part-popup button").length === 2`);
    } finally {
      served.close();
    }
  });

  test(`${name}: before a tab closes, it asks which version of a file should stay`, async () => {
    const served = await serveProject("SMALL");
    if (!served.openAlso) return;
    const { address } = served;
    const step = `[data-card="numbered"]`;
    const asks = `document.querySelector(".closing")`;
    const close = async () => {
      await browser.js(`(document.querySelector('[aria-label="Close <b>small</b>"]').click(), 1)`);
    };
    const press = async (words: string) => {
      const button = `[...document.querySelectorAll(".closing button")].find((one) => one.textContent === ${JSON.stringify(words)} && one.ariaDisabled !== "true")`;
      await until(browser, button, words);
      await browser.js(`(${button}.click(), 1)`);
    };
    const inFile = () => readFileSync(join(served.folder!, "numbered.sql"), "utf8");
    /** Types a letter, and changes the same file from outside before it is saved. */
    const both = async (tabName: string, editor: string, change: () => Promise<unknown>) => {
      await click(browser, step);
      await click(browser, tab(tabName));
      await until(browser, `document.querySelector("${editor}")`);
      await browser.js(`(document.querySelector("${editor}").focus(), 1)`);
      await until(browser, `document.activeElement?.matches("${editor}")`);
      await browser.key("m");
      await change();
      await until(browser, `document.querySelector(".choice")`);
    };
    const sql = (word: string) => `SELECT day, cups, '${word}' AS word FROM sales\n`;
    try {
      await open(address);
      await until(browser, `document.querySelector('[aria-label="Close <b>small</b>"]')`);
      await both("Code", ".editor .cm-content", () => writeCode(address, "numbered", sql("theirs")));

      // Somebody can stay, or look at both.
      await close();
      await until(browser, asks);
      const said = await text(browser, ".closing");
      assert.match(said, /which version of numbered\.sql should stay\?/);
      assert.match(said, /You typed in it here, and it was also changed outside of the board\./);
      assert.equal(await browser.js(`document.activeElement.matches(".closing")`), true);
      await browser.key("Escape");
      await until(browser, `!${asks}`);
      await click(browser, tab("Result"));
      await close();
      await press("Compare them");
      await until(browser, `!${asks} && document.querySelector(".choice")`);
      assert.equal((await tabs(browser)).length, 1);

      // An answer below the question is about the file, and not about the tab.
      await close();
      await until(browser, asks);
      await browser.js(`(document.querySelector(".both section:first-child button").click(), 1)`);
      await until(browser, `!${asks} && !document.querySelector(".choice")`);
      assert.equal((await tabs(browser)).length, 1);
      await both("Code", ".editor .cm-content", () => writeCode(address, "numbered", sql("theirs")));

      // Two files, one after the other. The tab only closes after both.
      await click(browser, tab("Story"));
      await browser.js(`([...document.querySelectorAll(".step .body button")][0]?.click(), 1)`);
      await until(browser, `document.querySelector(".step .body .cm-content")`);
      await both("Story", ".step .body .cm-content", () => writeStory(address, "numbered", "Theirs.\n"));
      await close();
      await press("Keep mine and close");
      await until(browser, `${asks}?.textContent.includes("numbered.md")`);
      assert.equal((await codeOf(address, "numbered"))[0], "m");
      await press("Keep the one in the file and close");
      await until(browser, `document.querySelectorAll(".project-tab").length === 0`);
      assert.equal(inFile()[0], "m");
      assert.equal(readFileSync(join(served.folder!, "stories", "numbered.md"), "utf8"), "Theirs.\n");
    } finally {
      served.close();
    }
  });

  test(`${name}: a tab with something that cannot be saved closes only after a second click`, async () => {
    const served = await serveProject("SMALL");
    if (!served.openAlso) return;
    const close = () => browser.js(`(document.querySelector('[aria-label="Close <b>small</b>"]').click(), 1)`);
    const says = (words: string) =>
      until(browser, `[...document.querySelectorAll(".part-toast")].some((one) => one.textContent.includes(${JSON.stringify(words)}))`, words);
    try {
      await open(served.address);
      // What stands in the scratchpad counts too.
      await click(browser, tab("Scratchpad"));
      await browser.js(`(document.querySelector(".tries > .part-button").click(), 1)`);
      await until(browser, `document.activeElement?.closest(".try")`);
      await refusing(browser, "code|tries/[0-9]+$", "The disk is full.");
      await browser.key("a");
      await close();
      await says("Try 1 is not saved yet.");
      await browser.js("(window.isRefusing = false, 1)");
      await browser.key("b");
      await until(browser, `!document.querySelector(".try .tone-note[role=alert]")`);

      await click(browser, `[data-card="numbered"]`);
      await click(browser, tab("Code"));
      await until(browser, `document.querySelector(".editor .cm-content")`);
      await browser.js(`(document.querySelector(".editor .cm-content").focus(), window.isRefusing = true, 1)`);
      await browser.key("m");
      await close();
      await says("The code of numbered is not saved yet.");
      assert.equal((await tabs(browser)).length, 1);
      await close();
      await until(browser, `document.querySelectorAll(".project-tab").length === 0`);
    } finally {
      served.close();
    }
  });

  test(`${name}: what was typed just before a tab closes is in the file`, async () => {
    const served = await serveProject("SMALL");
    if (!served.openAlso) return;
    try {
      await open(served.address);
      await click(browser, `[data-card="numbered"]`);
      await click(browser, tab("Code"));
      await until(browser, `document.querySelector(".editor .cm-content")`);
      await browser.js(`(document.querySelector(".editor .cm-content").focus(), 1)`);
      await browser.key("-");
      await browser.js(`(document.querySelector('[aria-label="Close <b>small</b>"]').click(), 1)`);
      await until(browser, `document.querySelectorAll(".project-tab").length === 0`);
      assert.match(readFileSync(join(served.folder!, "numbered.sql"), "utf8"), /^---/);
    } finally {
      served.close();
    }
  });

  test(`${name}: two projects stand next to each other, and both go on`, async () => {
    const served = await serveProject("SMALL");
    if (!served.openAlso) return;
    try {
      await open(served.address);
      await served.openAlso("other", project("Other", "SELECT 'mine' AS n"));
      await until(browser, `${on} === "Other" && ${shown(`[data-card="first"]`)}`);
      const at = await browser.js<{ x: number; y: number }>(
        `(({ x, y }) => ({ x: x + 30, y: y + 16 }))(document.querySelector('${tabOf("2")}').getBoundingClientRect())`,
      );
      await browser.js(`(window.canvas = ${shown(".canvas")}, 1)`);
      await browser.mouse("move", at.x, at.y);
      await browser.mouse("down", at.x, at.y);
      await browser.mouse("move", 900, 300);
      await browser.mouse("move", 1200, 500);
      await until(browser, `document.querySelector(".target")?.textContent === "On the right"`);
      await browser.mouse("up", 1200, 500);
      const both = `[...document.querySelectorAll(".project:not([hidden])")]`;
      await until(browser, `${both}.length === 2 && ${both}.every((one) => one.querySelector("[data-card]"))`);
      assert.deepEqual(
        await browser.js(`[...document.querySelectorAll(".project-tab[data-on] .project-name")].map((tab) => tab.textContent)`),
        ["<b>small</b>", "Other"],
      );
      // It is still the same one, only somewhere else.
      assert.equal(await browser.js(`window.canvas === document.querySelector("#project-2 .canvas")`), true);
      assert(await browser.js(`document.querySelector("#project-2").getBoundingClientRect().left > 700`));
      assert.equal(await browser.js(`Math.max(document.documentElement.scrollHeight - innerHeight, document.documentElement.scrollWidth - innerWidth)`), 0);

      // Each hears its own news. Until then, the cards look for their places in half the width.
      await nap(300);
      await click(browser, `#project-1 [data-card="numbered"]`);
      await click(browser, `#project-1 ${tab("Code")}`);
      await until(browser, `document.querySelector("#project-1 .cm-content")`);
      served.change!("numbered.sql", (text) => `${text}-- changed here\n`);
      await until(browser, `document.querySelector("#project-1 .cm-content")?.textContent.includes("changed here")`);
      await until(browser, `document.querySelector('#project-2 [data-card="second"]').textContent.includes("✓")`);
      // The arrangement is the same in both, so one key hides both.
      const hidden = `document.querySelectorAll(".room[data-hidden]").length`;
      await click(browser, `#project-2 [data-card="first"]`);
      for (const at of [1, 2]) {
        await browser.js(`(document.querySelector('#project-${at} [data-tab="Code"]').focus(), 1)`);
        await browser.key("p");
        await until(browser, `${hidden} === 2`);
        assert.equal(await browser.js(`document.activeElement.closest(".project")?.id + " " + document.activeElement.ariaLabel`), `project-${at} Show (P)`);
        await browser.key("p");
        await until(browser, `${hidden} === 0`);
      }

      // A new load of the page has both again.
      await open(served.address);
      await until(browser, `${both}.length === 2 && ${both}.every((one) => one.querySelector("[data-card]"))`);
      // Without a mouse, the menu of the tab brings it back.
      await browser.js(`(document.querySelector('${tabOf("2")}').focus(), document.activeElement.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true })), 1)`);
      await until(browser, `document.activeElement.matches(".part-popup")`);
      assert.equal(await text(browser, ".part-popup button"), "Show on the left");
      await browser.js(`(document.querySelector(".part-popup button").focus(), 1)`);
      await browser.key("Enter");
      await until(browser, `${both}.length === 1 && ${on} === "Other"`);
      assert.equal(await browser.js("document.activeElement.id"), "tab-2");
    } finally {
      served.close();
    }
  });

  test(`${name}: the last project of a side says that it still runs, and its menu goes with it`, async () => {
    const served = await serveProject("ASKING");
    if (!served.openAlso) return;
    try {
      await open(served.address);
      await served.openAlso("other", {
        "cakrawala.toml": `[project]\nname = "Other"\nformat = 1\n\n[nodes.first]\nrun = ["bash", "first.sh"]\ngives = "txt"\n`,
        "first.sh": "sleep 30\n",
      });
      await until(browser, `${on} === "Other" && ${shown(`[data-card="first"]`)}`);
      const menu = `(document.querySelector('${tabOf("2")}').dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true })), 1)`;
      await browser.js(menu);
      await until(browser, `document.querySelector(".part-popup")`);
      await browser.js(`(document.querySelectorAll(".part-popup button")[1].click(), 1)`);
      await until(browser, `document.querySelectorAll(".tabrow").length === 2`);
      // The question of the other one is no reason that P does nothing here.
      await click(browser, "#project-1 .top [data-kind=main]");
      await until(browser, `document.querySelector("#project-1 .ask .part-asked")`);
      await browser.js(`(document.querySelector('#project-2 [data-tab="Why"]').focus(), 1)`);
      await browser.key("p");
      await until(browser, `document.querySelector("#project-2 .room[data-hidden]")`);
      assert(await browser.js(`document.querySelector("#project-1 .ask .part-asked") !== null`));
      await browser.key("p");
      await until(browser, `!document.querySelector("#project-2 .room[data-hidden]")`);

      await click(browser, "#project-2 .top [data-kind=main]");
      await until(browser, `document.querySelector("#project-2 .ask .wants")`);
      await until(browser, `document.querySelector("#project-2 .ask [data-kind=main]:not([aria-disabled])")`);
      await click(browser, "#project-2 .ask [data-kind=main]");
      await until(browser, `document.querySelector('${tabOf("2")}').textContent.includes("running")`);
      await browser.js(menu);
      await until(browser, `document.querySelector(".part-popup")`);
      await browser.js(`(document.querySelector('[aria-label="Close Other"]').click(), 1)`);
      await until(browser, `document.querySelectorAll(".tabrow").length === 1`);
      await until(browser, `[...document.querySelectorAll(".part-toast")].some((one) => one.textContent.startsWith("Other is still running"))`);
      assert.equal(await browser.js(`document.querySelector(".part-popup")`), null);
    } finally {
      served.close();
    }
  });

  test(`${name}: after a question in any tab, the keyboard is in the panel of that tab`, async () => {
    const served = await serveProject("SMALL");
    if (!served.openAlso) return;
    try {
      await open(served.address);
      await click(browser, `[data-card="numbered"]`);
      await served.openAlso("other", {
        "cakrawala.toml": `[project]\nname = "Other"\nformat = 1\n\n[nodes.first]\nrun = ["bash", "first.sh"]\ngives = "txt"\n`,
        "first.sh": "echo first\n",
      });
      await until(browser, `${on} === "Other" && ${shown(`[data-card="first"]`)}`);
      await click(browser, `.project:not([hidden]) [data-card="first"]`);
      const runs = `[...document.querySelectorAll(".project:not([hidden]) .step button")].find((button) => button.textContent === "Run first")`;
      await until(browser, runs);
      await browser.js(`(${runs}.focus(), ${runs}.click(), 1)`);
      await until(browser, shown(".ask .wants"));
      await browser.key("Escape");
      await until(browser, `${shown(".ask")} === null`);
      assert.equal(await browser.js(`document.activeElement === ${shown(".step .body")}`), true);
    } finally {
      served.close();
    }
  });

  test(`${name}: a question says of which folder, and shows what is a command`, async () => {
    const served = await serveProject("SMALL");
    if (!served.openAlso) return;
    try {
      await open(served.address);
      const get = `run = ["bash", "-c", ${JSON.stringify(HOSTILE.replaceAll('"', "'"))}, "two  words", "\u05d0", "\u05d1"]\nallow = ["network"]\ngives = "txt"`;
      await served.openAlso("other", {
        "cakrawala.toml": `[project]\nname = "Same"\nformat = 1\n\n[nodes.first]\n${get}\n\n[nodes.second]\nrun = ["bash", "a.sh"]\ngives = "txt"\n`,
        "a.sh": "echo a\n",
      });
      await until(browser, `${on} === "Same" && ${shown(`[data-card="first"]`)}`);
      const press = async () => {
        await until(browser, shown(".part-tag"));
        await browser.js(`([...document.querySelectorAll(".project:not([hidden]) button")].find((button) => button.textContent === "Run 2 steps").click(), 1)`);
        await until(browser, shown(".wants"));
      };
      await press();
      const wants = shown(".wants");
      assert((await browser.js<string>(`${wants}.querySelector("p").textContent`)).endsWith("/other"));
      const words = await browser.js<[string, string][]>(
        `[...${wants}.querySelectorAll('[role="listitem"]')[0].querySelectorAll(".code span")].map((word) => [word.textContent, getComputedStyle(word).color])`,
      );
      assert.deepEqual(words.map(([word]) => word), ["bash", "-c", `\`${HOSTILE.replaceAll('"', "'")}\``, "`two  words`", "\u05d0", "\u05d1"]);
      // Two spaces are not one, and letters that go from right to left change no order.
      assert((await browser.js<string>(`${wants}.innerText`)).includes("two  words"));
      const [first, second] = await browser.js<number[]>(
        `[...${wants}.querySelectorAll('[role="listitem"]')[0].querySelectorAll(".code span")].slice(-2).map((word) => word.getBoundingClientRect().left)`,
      );
      assert(first! < second!, `${first} ${second}`);
      const [command, option, one, two] = words.map(([, colour]) => colour);
      assert.equal(new Set([command, option, one]).size, 3);
      assert.equal(one, two);
      assert.equal(await browser.js("window.isHtml"), undefined);
      const all = await browser.js<string>(`${wants}.innerText`);
      for (const part of ["uses the network", "sees only its own files", "what is started", "how it should work", "You are asked again"]) {
        assert(all.includes(part), `${part} in ${all}`);
      }
      // Nothing is cut off at the side, also in a narrow window.
      for (const width of [1440, 420]) {
        await browser.open("about:blank", width, 900);
        await browser.open(served.address, width, 900);
        await until(browser, `${on} === "Same" && ${shown(`[data-card="first"]`)}`);
        await press();
        assert(await browser.js(`${wants}.scrollWidth <= ${wants}.clientWidth`), `${width}`);
      }
    } finally {
      served.close();
    }
  });

  test(`${name}: two projects with the same name show their folders`, async () => {
    const served = await serveProject("SMALL");
    if (!served.openAlso) return;
    try {
      await open(served.address);
      await served.openAlso("other", project("Same", "SELECT 1 AS n"));
      await until(browser, `${on} === "Same"`);
      assert.deepEqual(await tabs(browser), ["<b>small</b>", "Same"]);
      await served.openAlso("third", project("Same", "SELECT 2 AS n"));
      await until(browser, `document.querySelectorAll(".tab-folder").length === 2`);
      assert.deepEqual(await tabs(browser), ["<b>small</b>", "Same other", "Same third"]);
    } finally {
      served.close();
    }
  });

  test(`${name}: many projects at once still get their answers`, async () => {
    const served = await serveProject("SMALL");
    if (!served.openAlso) return;
    try {
      await open(served.address);
      // Browsers open only six lines to one address.
      const many = 8;
      for (let n = 2; n <= many; n += 1) await served.openAlso(`p${n}`, project(`Project number ${n}`, `SELECT ${n} AS n`));
      await until(browser, `document.querySelectorAll(".project-tab").length === ${many}`);
      for (let n = 2; n <= many; n += 1) {
        await click(browser, tabOf(String(n)));
        await until(browser, `${on} === "Project number ${n}" && ${shown(`[data-card="first"]`)}`);
        await still(browser);
        await click(browser, `.project:not([hidden]) [data-card="first"]`);
        await click(browser, `.project:not([hidden]) ${tab("Code")}`);
        await until(browser, `${shown(".body .cm-content")}?.textContent === "SELECT ${n} AS n"`);
      }
      const over = `document.documentElement.scrollWidth - innerWidth`;
      assert.equal(await browser.js(over), 0);
      await browser.open("about:blank", 700, 700);
      await browser.open(served.address, 700, 700);
      await until(browser, shown("[data-card]"));
      assert.equal(await browser.js(over), 0);
      await click(browser, `[aria-label="Open another project"]`);
      await until(browser, `document.querySelector(".part-popup")`);
      await assertInside(browser, ".part-popup", 700);
    } finally {
      served.close();
    }
  });
}
