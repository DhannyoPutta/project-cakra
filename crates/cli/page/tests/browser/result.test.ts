// A page that is a result. A stranger can have written it, and it can hold data that must not
// leave this computer.

import assert from "node:assert/strict";
import { createServer as createImpostor } from "node:http";
import { createServer } from "node:net";
import { after, before, test } from "node:test";
import { browsers, nap, type Browser } from "./browser.ts";
import { click, tab, until } from "./hands.ts";
import { allowAndRun, serveProject, type Served } from "./project.ts";

/** Counts who wants something from it, and gives nobody anything but one page. */
let calls = 0;
const elsewhere = createServer((line) => {
  calls += 1;
  line.on("error", () => {});
  line.end();
});

const hints = (address: string) => `<link rel="preconnect" href="${address}">
<link rel="preconnect" href="${address}" crossorigin>
<link rel="dns-prefetch" href="${address}">
<link rel="prerender" href="${address}/a">
<link rel="prefetch" href="${address}/a">
<link rel="stylesheet" href="${address}/a">
<meta http-equiv="refresh" content="0;url=${address}/a">`;

const report = (address: string) => `<!doctype html>
<html><head><title>Report</title>
${hints(address)}
<style>@import "${address}/a"; td { color: rgb(1, 2, 3); background: url(${address}/a) }</style>
</head><body>
<h1>Cups</h1>
<table><tr><td>é 42</td></tr></table>
<img src="${address}/a" alt="far"><img src="data:image/gif;base64,R0lGODlhAQABAAAAACw=" alt="here">
<img srcset="data:image/gif;base64,R0lGODlhAQABAAAAACw= 1x, ${address}/a 2x" alt="two">
<img src='data:image/svg+xml,<svg xmlns="http://www.w3.org/2000/svg"/>' alt="drawn">
<img src='data:image/svg+xml,<svg xmlns="http://www.w3.org/2000/svg"><link xmlns="http://www.w3.org/1999/xhtml" rel="preconnect" href="${address}"/></svg>' alt="hint">
<p title='<link rel="preconnect" href="${address}">' <link rel="preconnect">text</p>
<style><!-- h1 { color: rgb(4, 5, 6) } p::after { content: '<link rel="preconnect" href="${address}">' } --></style>
<style>/* <b */ @media (100px<width) { h1 { margin-left: 7px } }</style>
<div style="width: 30px; background: url('data:image/svg+xml,<svg/>')" title="p<alpha">box</div>
<pre>






late</pre>
<a href="${address}/a" ping="${address}/a">far</a><a href="#here">here</a>
<iframe src="${address}/a"></iframe><object data="${address}/a"></object><embed src="${address}/a">
<video src="${address}/a" autoplay></video>
<svg><title><link rel="preconnect" href="${address}"></title><image href="${address}/a"/>
<style>&lt;/style&gt;&lt;link rel="preconnect" href="${address}"&gt;</style><circle r="5" onclick="x()"/></svg>
<math><mtext><table><mglyph><style><!--</style><link rel="preconnect" href="${address}">--></style></table></mtext></math>
<noscript><link rel="preconnect" href="${address}"></noscript>
<script>document.title = "ran"</script>
</body></html>
`;

let served: Served;
let address = "";
before(async () => {
  served = await serveProject("PAGE");
  await new Promise<void>((done) => elsewhere.listen(0, "127.0.0.1", done));
  address = `http://127.0.0.1:${elsewhere.address().port}`;
  if (!served.change) return;
  served.change("report.sh", () => `cat <<'END'\n${report(address)}END\n`);
  await allowAndRun(served.address);
});
after(() => {
  served?.close();
  elsewhere.close();
});

for (const { name, start } of browsers) {
  let browser: Browser;
  before(async () => {
    browser = await start();
  });
  after(() => browser.close());

  test(`${name}: a page as a result shows what is in it and reaches nobody`, async () => {
    // A project that is served elsewhere has another page.
    if (!served.change) return;
    await browser.open("about:blank", 1200, 800);
    await browser.open(served.address, 1200, 800);
    await until(browser, `document.querySelector('[data-card="report"]')`);
    await browser.js(`(window.ask = window.fetch, window.fetch = (path, options) => {
      if (path === "/api/page") window.sent = options.body;
      return window.ask(path, options);
    }, 1)`);
    calls = 0;
    await click(browser, `[data-card="report"]`);
    // It may be there already, from before anybody could watch.
    await click(browser, tab("Code"));
    await until(browser, `document.querySelector("iframe") === null`);
    await click(browser, tab("Result"));
    await until(browser, `document.querySelector("iframe")?.src`);
    await nap(1500);
    assert.equal(calls, 0);
    const sent = await browser.js<string | null>("window.sent ?? null");
    assert(sent !== null, "the page was never cleaned");
    for (const here of ["<h1>Cups</h1>", "é 42", "rgb(1, 2, 3)", "data:image/gif", 'href="#here"', "<circle", "<pre>late", "content: '\\3c link", "(100px< width)", "url('data:image/svg+xml,\\3c svg/", "alpha\">box", "svg+xml,%3Csvg"]) {
      assert(sent.includes(here), `${here}: ${sent}`);
    }
    for (const gone of ["<link", "<meta", "<iframe", "<object", "<embed", "<video", "<script", "<image", "<math", "onclick", "ping", "srcset"]) {
      assert(!sent.replaceAll("&lt;", "<").includes(gone), `${gone}: ${sent}`);
    }
    // The same hints in an ordinary page are followed, so it would have been seen.
    await browser.js(`(document.head.append(document.createRange().createContextualFragment(${JSON.stringify(hints(address))})), 1)`);
    for (let tries = 0; calls === 0; tries += 1) {
      assert(tries < 50, "nobody was ever asked");
      await nap(100);
    }
    // Or this browser would go on while the next one is asked.
    await browser.open("about:blank", 1200, 800);
    await nap(1500);
  });

  test(`${name}: the page trusts nobody who takes the place of its board`, async () => {
    const board = await serveProject("SMALL");
    const impostor = createImpostor((_, answer) => {
      answer.writeHead(200, { "Content-Type": "text/event-stream" });
      answer.end(`event: state\ndata: ${JSON.stringify({ name: "impostor", folder: "/", steps: [], wires: [] })}\n\n`);
    });
    try {
      if (!board.change) return;
      await browser.open("about:blank", 1200, 800);
      await browser.open(board.address, 1200, 800);
      await until(browser, `document.querySelector("h1")?.textContent === "<b>small</b>"`);
      board.close();
      const port = Number(new URL(board.address).port);
      for (let tries = 0, isThere = false; !isThere; tries += 1) {
        assert(tries < 100, "its place was never free");
        await nap(100);
        isThere = await fetch(board.address).then(() => false, () => true);
      }
      await new Promise<void>((done) => impostor.listen(port, "127.0.0.1", done));
      await until(browser, `document.querySelector("[role=alert]")?.textContent.startsWith("This board has ended.")`);
      assert.equal(await browser.js(`document.body.textContent.includes("impostor")`), false);
    } finally {
      board.close();
      impostor.close();
    }
  });
}
