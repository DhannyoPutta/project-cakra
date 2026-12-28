// Each change of the look, made in the file and by a script, gives the same picture (D54).

import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { browsers, type Browser } from "./browser.ts";
import { click, tab, text, until } from "./hands.ts";
import { CHANGES } from "./looks.ts";
import { allowAndRun, putBack, serveProject, type Served } from "./project.ts";

for (const { name, start } of browsers) {
  let browser: Browser;
  let served: Served;
  before(async () => {
    served = await serveProject("LOOKS", true);
    await putBack(served.address);
    await allowAndRun(served.address);
    browser = await start();
    await browser.open(served.address, 1500, 1500);
    await until(browser, `document.querySelector("[data-card]")`);
    await click(browser, tab("Views"));
    await until(browser, `document.querySelectorAll(".views .part-now").length === ${CHANGES.length * 3}`);
  });
  after(async () => {
    await browser.close();
    served.close();
  });

  CHANGES.forEach(({ title }, i) => {
    test(`${name}: ${title}`, async () => {
      const card = (which: number) => `.views .view-card:nth-child(${3 * i + which})`;
      const picture = (which: number) => browser.js<string>(`document.querySelector("${card(which)} .part-figure").innerHTML`);
      const [usual, own, script] = [await picture(1), await picture(2), await picture(3)];
      assert.notEqual(own, usual);
      assert.equal(script, own);
      // Nothing is only half understood.
      assert.doesNotMatch(await text(browser, card(2)), /nothing here is called|Line \d/);
    });
  });
}
