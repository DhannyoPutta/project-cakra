// The story of a step: what it looks like, writing it, what stands inside of it, and its
// beginning on the board.

import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import type { Part } from "../../src/panel/areas.ts";
import { browsers, nap, type Browser } from "./browser.ts";
import { click, goTo, still, tab, text, until } from "./hands.ts";
import { arrange, HOSTILE, putBack, runAll, serveProject, storyOf, writeCode, writeStory, type Served } from "./project.ts";

const STORY = ".story .cm-content";
const CARD = `${STORY} .view-card`;
const isSaved = `document.querySelector(".step [role=status]")?.textContent === "Saved"`;
const layer = `[...document.querySelectorAll("button")].find((one) => one.textContent.startsWith("Stories:"))`;
/** The smallest picture that there is: one point. */
const POINT = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

for (const { name, start } of browsers) {
  let browser: Browser;
  let served: Served;
  before(async () => {
    served = await serveProject("STORY");
    await putBack(served.address);
    await runAll(served.address);
    browser = await start();
  });
  after(async () => {
    await browser?.close();
    served?.close();
  });

  const open = async (step: string) => {
    await browser.open("about:blank", 1400, 1500);
    await browser.open(served.address, 1400, 1500);
    await until(browser, `document.querySelector("[data-card]")`);
    await still(browser);
    await show(step);
  };
  const show = async (step: string) => {
    await click(browser, `[data-card="${step}"]`);
    await click(browser, tab("Story"));
    await until(browser, `document.querySelector("${STORY}")?.ariaLabel === "Story of ${step}"`);
  };
  const type = async (words: string) => {
    for (const letter of words) await browser.key(letter === "\n" ? "Enter" : letter);
  };
  /** The cursor to the end of the story. */
  const goIn = async () => {
    await browser.js(`(document.querySelector("${STORY}").focus(), 1)`);
    for (let i = 0; i < 40; i += 1) await browser.key("ArrowDown");
    await browser.key("End");
  };
  /** Firefox empties what an event of a script brings along, so it gets it in another way. */
  const paste = (bytes: string, name: string) =>
    browser.js(`(() => {
      const files = new DataTransfer();
      files.items.add(new File([${bytes}], ${JSON.stringify(name)}, { type: "image/png" }));
      const event = new ClipboardEvent("paste", { bubbles: true, cancelable: true });
      Object.defineProperty(event, "clipboardData", { value: files });
      document.querySelector("${STORY}").dispatchEvent(event);
      return 1;
    })()`);
  const press = async (where: string, words: string) => {
    const button = `[...document.querySelectorAll(${JSON.stringify(`${where} button`)})].find((one) => (one.ariaLabel ?? one.textContent) === ${JSON.stringify(words)} && one.ariaDisabled !== "true" && !one.ariaDisabled)`;
    await until(browser, button, `${words} in ${where}`);
    await browser.js(`(${button}.id = "pressed", ${button}.scrollIntoView({ block: "center" }), 1)`);
    await nap(100);
    await click(browser, "#pressed");
    await browser.js(`(document.querySelector("#pressed")?.removeAttribute("id"), 1)`);
  };
  const has = async (where: string, words: string) => {
    for (let tries = 0; ; tries += 1) {
      const now = await text(browser, where);
      if (now.includes(words)) return;
      assert(tries < 200, `never ${words} in ${now}`);
      await nap(50);
    }
  };
  const inFile = async (step: string, isSo: (text: string) => boolean) => {
    for (let tries = 0; ; tries += 1) {
      const now = await storyOf(served.address, step);
      if (isSo(now)) return now;
      assert(tries < 100, now);
      await nap(50);
    }
  };

  test(`${name}: a story shows results, and all of its texts are only text`, async () => {
    await open("daily");
    // The marks of Markdown are hidden, and all else is as somebody wrote it.
    assert.equal(await text(browser, `${STORY} .is-heading-1`), `Cups ${HOSTILE}`);
    await has(`${STORY} .value b`, "406");
    await until(browser, `document.querySelector("${CARD} path.part-line")`);
    assert.equal(await text(browser, `${CARD} h3`), HOSTILE);
    // A drawing, and for screen readers the same in MathML.
    await until(browser, `document.querySelector("${STORY} .equation .mfrac")`);
    assert.equal(await browser.js(`document.querySelectorAll("${STORY} .equation mfrac").length`), 1);
    assert.equal(await browser.js("window.isHtml"), undefined);
    assert.equal(await browser.js(`document.querySelector(".story from-project")`), null);
    // Nothing is loaded from elsewhere, and nothing opens but a page.
    assert.equal(await browser.js(`document.querySelectorAll(".story img.picture").length`), 0);
    await has(STORY, "far away is not shown, because it is not in stories/pictures");
    const links = `[...document.querySelectorAll(".story [data-address]")].map((link) => link.dataset.address)`;
    assert.deepEqual(await browser.js(links), ["https://example.org/cups"]);
    assert.equal(await browser.js(`document.querySelectorAll(".story a").length`), 0);
  });

  test(`${name}: one sees what it looks like while one writes`, async () => {
    await open("total");
    await has(".story .cm-placeholder", "What does this step do");
    await goIn();
    await type("# Sum\n\nIt is *all* of ");
    await until(browser, `document.querySelector("${STORY} .is-heading-1")?.textContent === "Sum"`);
    await until(browser, `document.querySelector("${STORY} .is-italic")?.textContent === "all"`);
    await press(".tools", "Value");
    await press(".part-popup", "total 406");
    await has(`${STORY} .cm-line:last-child`, "{total}");
    await type(" cups");
    await has(`${STORY} .cm-line:last-child .value`, "406");
    await until(browser, isSaved);
    assert.equal(await inFile("total", (now) => now.includes("cups")), "# Sum\n\nIt is *all* of {total} cups");
    // The marks come back where one works.
    await browser.control("b");
    await until(browser, `document.querySelector("${STORY} .is-bold")?.textContent === "**cups**"`);
    // One Ctrl-Z for one click, also after another tab was open.
    await click(browser, tab("Code"));
    await until(browser, `!document.querySelector(".story")`);
    await click(browser, tab("Story"));
    await until(browser, `document.querySelector("${STORY} .is-bold")?.textContent === "cups"`);
    await browser.js(`(document.querySelector("${STORY}").focus(), 1)`);
    await browser.control("z");
    await until(browser, `!document.querySelector("${STORY} .is-bold")`);
    await inFile("total", (now) => now === "# Sum\n\nIt is *all* of {total} cups");
    await until(browser, isSaved);
  });

  test(`${name}: a click and the arrow keys open the text of an equation, and a wrong card tells how`, async () => {
    const equation = `${STORY} .equation`;
    const raw = `[...document.querySelectorAll("${STORY} .is-raw")].map((one) => one.textContent).join("|")`;
    await writeStory(served.address, "total", "One.\n\n$$a^2$$\n\nTwo.\n\n```card\nvalue = \"totl\"\n```\n");
    await open("total");
    await until(browser, `document.querySelector("${equation}")`);
    assert.equal(await browser.js(raw), "");
    await click(browser, equation);
    await until(browser, `${raw} === "$$a^2$$"`);
    // What comes of it stays below what one writes.
    assert.equal(await browser.js(`document.querySelectorAll("${equation} .katex-html .msupsub").length`), 1);
    await click(browser, `${STORY} .cm-line`);
    await until(browser, `${raw} === ""`);
    for (const key of ["ArrowDown", "ArrowDown"]) await browser.key(key);
    await until(browser, `${raw} === "$$a^2$$"`);
    for (const key of ["ArrowDown", "ArrowDown"]) await browser.key(key);
    await until(browser, `${raw} === ""`);
    for (const key of ["ArrowUp", "ArrowUp"]) await browser.key(key);
    await until(browser, `${raw} === "$$a^2$$"`);
    await has(CARD, "there is no step totl. Did you mean total?");
    await click(browser, `${CARD} .soft`);
    await until(browser, `${raw}.includes("totl")`);
  });

  test(`${name}: an equation has its own letters, says what is wrong, and does nothing else`, async () => {
    const equation = `${STORY} .equation`;
    const count = (what: string) => browser.js(`document.querySelectorAll("${equation} ${what}").length`);
    const hostile = "\\href{https://example.org}{a} \\includegraphics{https://example.org/a.png} \\htmlId{x}{b} \\text{<img src=x>}";
    // One like this would hold up the page for minutes.
    const frozen = `$$\\def\\a{${"x".repeat(1000)}}${"\\a".repeat(400)}$$`;
    await writeStory(served.address, "total", `One $\\sum_{i=1}^n x_i$ and $$\\int_0^1 x\\,dx$$ here.\n\n$$${hostile}$$\n\n$$\\frac{a$$\n\n$$\\nonsense x$$\n\n${frozen}\n`);
    await open("total");
    await until(browser, `document.querySelectorAll("${equation}").length === 6`);
    // The letters come with the page. Without them, others would stand there.
    const fonts = `[...document.fonts].filter(({ family, status }) => family.includes("KaTeX") && status === "loaded").length`;
    assert.equal(await browser.js(fonts), 20);
    assert.equal(await browser.js(`document.fonts.check("16px KaTeX_Math")`), true);
    assert.equal(await count(":is(a, img, #x)"), 0);
    const said = await text(browser, STORY);
    assert(said.includes("It cannot be drawn: something is missing at its end, such as a }."), said);
    assert(said.includes("It cannot be drawn: \\nonsense is not known."), said);
    assert(said.includes("\\frac{a"), said);
    assert(said.includes("It cannot be drawn: \\def cannot be used here."), said);
    const outside = `performance.getEntriesByType("resource").filter(({ name }) => !name.startsWith(location.origin) && !name.startsWith("blob:")).length`;
    assert.equal(await browser.js(outside), 0);
  });

  test(`${name}: a chart is made, changed and deleted without its text`, async () => {
    await writeStory(served.address, "total", "Before.\n");
    await open("total");
    await has(STORY, "Before.");
    await press(".tools", "Chart");
    await until(browser, `document.activeElement?.matches(".card-form .text input")`);
    await type("Cups");
    await press(".card-form", "+ Line, bars, points or band");
    await until(browser, `document.querySelector(".two .view-card path.part-line")`);
    await press(".card-form", "Add card");
    await until(browser, `!document.querySelector(".card-form") && document.querySelector("${CARD} path.part-line")`);
    const card = (title: string) => `\`\`\`card\ntitle = "${title}"\nacross = "day"\ndraw = [\n  { line = "cups", from = "daily" },\n]\n\`\`\``;
    assert.equal(await inFile("total", (now) => now.includes("Cups")), `Before.\n\n${card("Cups")}\n\n`);

    await press(CARD, "More about the card Cups");
    await press(CARD, "Change");
    await until(browser, `document.activeElement?.matches(".card-form .text input")`);
    await browser.key("End");
    await type(" sold");
    await press(".card-form", "Save card");
    await has(`${CARD} h3`, "Cups sold");
    await inFile("total", (now) => now === `Before.\n\n${card("Cups sold")}\n\n`);

    await press(CARD, "More about the card Cups sold");
    await press(CARD, "Delete");
    await has(CARD, "Delete this card?");
    await press(CARD, "Delete");
    await until(browser, `!document.querySelector("${CARD}")`);
    assert.equal((await inFile("total", (now) => !now.includes("card"))).trim(), "Before.");
  });

  test(`${name}: what is not done yet stays while another tab shows`, async () => {
    await writeStory(served.address, "total", "Before.\n");
    await open("total");
    await has(STORY, "Before.");
    await press(".tools", "Chart");
    await until(browser, `document.activeElement?.matches(".card-form .text input")`);
    await type("Half");
    await click(browser, tab("Result"));
    await until(browser, `!document.querySelector(".story")`);
    await click(browser, tab("Story"));
    await until(browser, `document.querySelector(".card-form .text input")?.value === "Half"`);
    // Without it, one goes on in the text.
    await press(".card-form", "Cancel");
    await until(browser, `document.activeElement?.matches("${STORY}")`);
    // A picture is saved a little later, and goes to the end if nobody sees the text.
    await paste(`Uint8Array.from(atob("${POINT}"), (letter) => letter.charCodeAt(0))`, "a.png");
    await browser.js(`(document.querySelector(${JSON.stringify(tab("Result"))}).click(), 1)`);
    await inFile("total", (now) => /^Before\.\n\n!\[\]\(pictures\/total-\d+\.png\)\s*$/.test(now));
  });

  test(`${name}: Ctrl and a click open a page, and never hand over this one`, async () => {
    await writeStory(served.address, "total", "First.\n\nSee [the page](https://example.org/a).\n");
    await open("total");
    const link = `${STORY} [data-address]`;
    await until(browser, `document.querySelector("${link}")`);
    await browser.js(`(window.open = (...all) => void (window.opened = all.join(" ")), 1)`);
    await click(browser, link);
    assert.equal(await browser.js("window.opened"), undefined);
    await browser.js(`(document.querySelector("${link}").dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, ctrlKey: true })), 1)`);
    assert.equal(await browser.js("window.opened"), "https://example.org/a _blank noopener,noreferrer");
  });

  test(`${name}: the story is there again after a mistake in the project`, async () => {
    const { change } = served;
    if (!change) return;
    await writeStory(served.address, "total", "Here.\n");
    await open("daily");
    change("cakrawala.toml", (now) => now.replace("[nodes.total]", "[nodes.total"));
    await until(browser, `document.body.textContent.includes("cakrawala.toml")`);
    await click(browser, `[data-card="total"]`);
    await click(browser, tab("Story"));
    await nap(500);
    change("cakrawala.toml", (now) => now.replace("[nodes.total\n", "[nodes.total]\n"));
    await has(STORY, "Here.");
  });

  test(`${name}: a pasted picture is a file of the project`, async () => {
    await writeStory(served.address, "total", "Look:\n");
    await open("total");
    await has(STORY, "Look:");
    await goIn();
    await paste(`Uint8Array.from(atob("${POINT}"), (letter) => letter.charCodeAt(0))`, "../../evil.html");
    await until(browser, `document.querySelector("${STORY} img.picture")?.naturalWidth === 1`);
    await inFile("total", (now) => /^Look:\n\n!\[\]\(pictures\/total-\d+\.png\)\s*$/.test(now));
    // What is no picture is not taken.
    await paste(`"<script>"`, "page.png");
    await until(browser, `document.querySelector(".writing [role=alert]")`);
    assert.equal((await storyOf(served.address, "total")).split("![]").length, 2);
  });

  test(`${name}: what somebody else writes shows, and never replaces what was typed`, async () => {
    await writeStory(served.address, "total", "One.\n");
    await open("total");
    await has(STORY, "One.");
    await writeStory(served.address, "total", "Two.\n");
    await until(browser, `document.querySelector("${STORY}").textContent === "Two."`);
    // Deleting all of it deletes the file.
    await goIn();
    await browser.control("a");
    await browser.key("Backspace");
    await inFile("total", (now) => now === "");
    await until(browser, `document.querySelector(".story .cm-placeholder")`);
  });

  test(`${name}: each story begins on the board, and a click opens it`, async () => {
    await writeStory(served.address, "total", "# The sum\n\nIt is **{total}** cups.\n");
    await open("daily");
    assert.equal(await browser.js(`document.querySelectorAll(".note").length`), 0);
    await browser.js(`(${layer}.click(), 1)`);
    await until(browser, `document.querySelectorAll(".note").length === 2`);
    assert.equal(await browser.js(`${layer}.textContent`), "Stories: on");
    assert.equal(await text(browser, `[data-note="total"]`), "totalThe sum. It is 406 cups.");
    assert(!(await text(browser, `[data-note="daily"]`)).includes("**"));
    assert.equal(await browser.js(`document.querySelector(".note from-project")`), null);
    await click(browser, tab("Result"));
    await click(browser, `[data-note="total"]`);
    await until(browser, `document.querySelector("${STORY}")?.ariaLabel === "Story of total"`);
    // It stays on for as long as the page is open.
    await browser.open(served.address, 1400, 1500);
    await until(browser, `document.querySelectorAll(".note").length === 2`);
    await browser.js(`(${layer}.click(), 1)`);
    await until(browser, `document.querySelectorAll(".note").length === 0`);
  });

  test(`${name}: an earlier run has the story that it had`, async () => {
    await writeStory(served.address, "total", "As it was.\n");
    // Only what runs is a run.
    await writeCode(served.address, "total", "SELECT sum(cups)::INTEGER + 1 AS cups FROM daily\n");
    await runAll(served.address);
    await writeStory(served.address, "total", "Later.\n");
    await writeCode(served.address, "total", "SELECT sum(cups)::INTEGER + 2 AS cups FROM daily\n");
    await runAll(served.address);
    await writeStory(served.address, "total", "As it is.\n");
    // The runs and the story next to each other.
    const parts: Part[] = [{ is: "tabs", tabs: ["Result", "Story"] }, { is: "tabs", tabs: ["History", "Views"] }];
    await arrange(served.address, { is: "split", way: "column", sizes: [1, 1], parts: [{ is: "cards" }, { is: "split", way: "row", sizes: [1, 1], parts }] });
    await open("total");
    await has(STORY, "As it is.");
    await click(browser, tab("History"));
    await until(browser, `document.querySelector(".one-run")`);
    const look = (at: number) => click(browser, `.history section:first-child li:nth-child(${at}) .one-run`);
    await look(1);
    await until(browser, `document.querySelector(".past-line")`);
    await click(browser, `[data-card="total"]`);
    await until(browser, `document.querySelector("${STORY}")?.textContent === "Later."`);
    // The other story comes with the other run, and with the values of then.
    await click(browser, tab("History"));
    await until(browser, `document.querySelector(".one-run")`);
    await look(2);
    await until(browser, `document.querySelector("${STORY}")?.textContent === "As it was."`);
    assert.equal(await browser.js(`document.querySelector(".tools")`), null);
    assert.equal(await browser.js(`document.querySelector("${STORY}").isContentEditable`), false);
  });

  test(`${name}: a ready-made part stands in a story, with a look of its own`, async () => {
    await putBack(served.address);
    const apart = (line: string) => browser.js<number>(`(([title, line]) => line.top - title.bottom)(
      ["${CARD} .title-line", "${CARD} ${line}"].map((one) => document.querySelector(one).getBoundingClientRect()))`);
    const card = `title = "By day"\nshow = { part = "scatter_plot", from = "daily", across = "day", of = "cups" }\n[style]\nup = { name = "Sold" }\n`;
    await writeStory(served.address, "daily", `Before.\n\n\`\`\`card\n${card}\`\`\`\n\nAfter.\n`);
    await open("daily");
    await until(browser, `document.querySelector("${CARD} .part-answers")`, await text(browser, STORY));
    await has(`${CARD} .part-about`, "cups by day, 28 points");
    await until(browser, `[...document.querySelectorAll("${CARD} .part-answers text")].some((one) => one.textContent === "Sold")`);
    await goTo(browser, `${CARD} .part-answers`, 15, "15 November 2026cups15");
    const about = await apart(".part-about");
    await writeStory(served.address, "daily", `Before.\n\n\`\`\`card\nnote = "It rained."\n${card}\`\`\`\n\nAfter.\n`);
    await until(browser, `document.querySelector("${CARD} .card-note")`);
    assert.equal(await apart(".card-note"), about);
  });
}
