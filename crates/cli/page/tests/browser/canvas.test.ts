// The canvas in real browsers, on the page of `try/`.

import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { browsers, nap, type Browser } from "./browser.ts";
import { until } from "./hands.ts";
import { serve } from "./page.ts";

const [WIDTH, HEIGHT] = [1440, 900];

let address = "";
let server: Awaited<ReturnType<typeof serve>>;
before(async () => {
  server = await serve();
  address = server.address;
});
after(() => server.close());

type Card = {
  name: string; x: number; y: number; width: number; height: number; chosen: boolean;
};

/** Runs once in the page, and gives the tests what they look at. */
const HELPERS = `Object.assign(window, {
  look() {
    const world = new DOMMatrix(getComputedStyle(document.querySelector(".world")).transform);
    const cards = [...document.querySelectorAll("[data-card]")].map((card) => {
      const at = new DOMMatrix(getComputedStyle(card).transform);
      return { name: card.dataset.card, x: card.offsetLeft + at.e, y: card.offsetTop + at.f, width: card.offsetWidth,
        height: card.offsetHeight, chosen: card.getAttribute("aria-pressed") === "true" };
    });
    return { cards, view: { x: world.e, y: world.f, zoom: world.a },
      focus: document.activeElement?.dataset?.card ?? null,
      landing: document.querySelector(".landing") !== null };
  },
  ends() {
    const near = (box, x, y) => Math.hypot(box.x + box.width / 2 - x, box.y + box.height / 2 - y);
    const points = [...document.querySelectorAll(".points .solid")]
      .map((point) => point.getBoundingClientRect());
    return Math.max(...[...document.querySelectorAll(".wires path")].flatMap((path) => {
      const toWindow = path.getScreenCTM();
      // Without the arrow, which comes after the wire.
      const wire = path.cloneNode();
      wire.setAttribute("d", path.getAttribute("d").split("M").slice(0, 2).join("M"));
      return [0, wire.getTotalLength()].map((length) => {
        const { x, y } = wire.getPointAtLength(length).matrixTransform(toWindow);
        return Math.min(...points.map((point) => near(point, x, y)));
      });
    }));
  },
  settled() {
    return new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(() => done(1))));
  },
}) && 1`;

type Look = {
  cards: Card[];
  view: { x: number; y: number; zoom: number };
  focus: string | null;
  landing: boolean;
};

async function look(browser: Browser): Promise<Look> {
  await browser.js("settled()");
  return browser.js<Look>("look()");
}

async function open(browser: Browser, cards: number, more = "") {
  // Nothing that an earlier test left pressed.
  await browser.mouse("up", 0, 0);
  await browser.open(`${address}?cards=${cards}${more}`, WIDTH, HEIGHT);
  for (let tries = 0; !(await browser.js(`document.querySelector("[data-card]") !== null`)); ) {
    assert((tries += 1) < 100, "no cards");
    await nap(50);
  }
  await browser.js(HELPERS);
}

const find = ({ cards }: Look, name: string) => cards.find((card) => card.name === name)!;

/** The middle of the head of a card, in the window. */
async function grip(browser: Browser, name: string): Promise<{ x: number; y: number }> {
  const code = `(({ x, y, width }) => ({ x: x + width / 2, y: y + 12 }))(
    document.querySelector('[data-card="${name}"]').getBoundingClientRect())`;
  return browser.js(code);
}

for (const { name, start } of browsers) {
  let browser: Browser;
  before(async () => {
    browser = await start();
  });
  after(() => browser.close());

  test(`${name}: a card lands where it was let go, however quick that was`, async () => {
    await open(browser, 6);
    const before = await look(browser);
    const { name: card, x } = before.cards[0]!;
    const at = await grip(browser, card);
    // All in one go, so that nothing is drawn in between.
    await browser.js(`(() => {
      const glass = document.querySelector(".glass");
      const send = (kind, x, y, to = window) => to.dispatchEvent(new PointerEvent(kind,
        { bubbles: true, isPrimary: true, button: 0, buttons: kind === "pointerup" ? 0 : 1, clientX: x, clientY: y }));
      send("pointerdown", ${at.x}, ${at.y}, glass);
      send("pointermove", ${at.x} - 100, ${at.y});
      send("pointermove", ${at.x} - 300, ${at.y});
      send("pointerup", ${at.x} - 400, ${at.y});
      return 1;
    })()`);
    const after = await look(browser);
    const should = Math.round((x - 400 / before.view.zoom) / 20) * 20;
    assert.equal(find(after, card).x, should);
  });

  test(`${name}: a second finger does not move the card that the first one holds`, async () => {
    await open(browser, 6);
    const before = await look(browser);
    const { name: card, x } = before.cards[0]!;
    const at = await grip(browser, card);
    await browser.js(`(() => {
      const send = (kind, pointerId, x, to = window) => to.dispatchEvent(new PointerEvent(kind,
        { bubbles: true, pointerId, isPrimary: pointerId === 1, button: 0,
          buttons: kind === "pointerup" ? 0 : 1, clientX: x, clientY: ${at.y} }));
      send("pointerdown", 1, ${at.x}, document.querySelector(".glass"));
      send("pointermove", 1, ${at.x} - 200);
      send("pointermove", 2, ${at.x} + 300);
      send("pointerup", 2, ${at.x} + 300);
      send("pointercancel", 2, ${at.x} + 300);
      send("pointerup", 1, ${at.x} - 400);
      return 1;
    })()`);
    const should = Math.round((x - 400 / before.view.zoom) / 20) * 20;
    assert.equal(find(await look(browser), card).x, should);
  });

  test(`${name}: a dragged card shows where it lands, and lands there`, async () => {
    await open(browser, 6);
    const [first] = (await look(browser)).cards;
    const from = await grip(browser, first!.name);
    await browser.mouse("down", from.x, from.y);
    await browser.mouse("move", from.x + 30, from.y - 60);
    await browser.mouse("move", from.x + 33, from.y - 68);
    const during = await look(browser);
    assert(during.landing);
    assert.equal(find(during, first!.name).x, first!.x + 33);
    assert((await browser.js<number>("ends()")) < 1, "a wire left its connection point");
    await browser.mouse("up", from.x + 33, from.y - 68);
    const after = await look(browser);
    const card = find(after, first!.name);
    assert.deepEqual([card.x, card.y], [first!.x + 40, first!.y - 60]);
    assert(!after.landing && !card.chosen, "a drag is not a click");
    assert.deepEqual(after.view, during.view, "the board stays where it is after a drag");
    assert((await browser.js<number>("ends()")) < 1);
  });

  test(`${name}: a card dropped on another goes next to it`, async () => {
    await open(browser, 6);
    const [first, second] = (await look(browser)).cards;
    const from = await grip(browser, first!.name);
    const to = await grip(browser, second!.name);
    await browser.mouse("down", from.x, from.y);
    await browser.mouse("move", to.x - 5, to.y);
    await browser.mouse("move", to.x, to.y);
    await browser.mouse("up", to.x, to.y);
    const { cards } = await look(browser);
    const [one, other] = cards;
    assert(one!.x !== first!.x || one!.y !== first!.y);
    const isApart =
      one!.x >= other!.x + other!.width + 20 || other!.x >= one!.x + one!.width + 20 ||
      one!.y >= other!.y + other!.height + 20 || other!.y >= one!.y + one!.height + 20;
    assert(isApart && one!.x % 20 === 0 && one!.y % 20 === 0);
  });

  test(`${name}: Escape ends a drag and changes nothing`, async () => {
    await open(browser, 6);
    const before = await look(browser);
    const from = await grip(browser, before.cards[0]!.name);
    await browser.mouse("down", from.x, from.y);
    await browser.mouse("move", from.x + 100, from.y + 100);
    assert((await look(browser)).landing);
    await browser.key("Escape");
    assert(!(await look(browser)).landing);
    await browser.mouse("move", from.x + 200, from.y + 100);
    await browser.mouse("up", from.x + 200, from.y + 100);
    assert.deepEqual((await look(browser)).cards, before.cards);
  });

  test(`${name}: a card held at the edge moves the board along`, async () => {
    await open(browser, 6);
    const before = await look(browser);
    const card = before.cards[0]!;
    const from = await grip(browser, card.name);
    await browser.mouse("down", from.x, from.y);
    await browser.mouse("move", WIDTH - 60, 400);
    await browser.mouse("move", WIDTH - 20, 400);
    const start = Date.now();
    let during = await look(browser);
    while (during.view.x > before.view.x - 200) {
      assert(Date.now() - start < 5000, "the board stands still");
      await nap(20);
      during = await look(browser);
    }
    // 200 pixels, however many frames the browser shows.
    assert(Date.now() - start > 200, "the board races");
    await browser.mouse("up", WIDTH - 20, 400);
    const after = await look(browser);
    const moved = find(after, card.name);
    assert(moved.x - card.x > WIDTH - 20 - from.x + 60, "the card did not go along");
    assert(moved.x % 20 === 0 && moved.y % 20 === 0);
  });

  test(`${name}: a card that is at the edge already does not move the board`, async () => {
    await open(browser, 6);
    const card = (await look(browser)).cards[0]!;
    const at = await grip(browser, card.name);
    // To the left edge, by two fingers.
    await browser.wheel(at.x, at.y, { x: Math.round(at.x) - 40, y: 1 });
    const before = await look(browser);
    const edge = await grip(browser, card.name);
    assert(edge.x < 50);
    await browser.mouse("down", edge.x, edge.y);
    await browser.mouse("move", edge.x + 5, edge.y + 30);
    await nap(200);
    assert.deepEqual((await look(browser)).view, before.view);
    await browser.key("Escape");
    await browser.mouse("up", edge.x, edge.y);
  });

  test(`${name}: a drag goes on if the window loses the focus`, async () => {
    await open(browser, 6);
    const from = await grip(browser, (await look(browser)).cards[0]!.name);
    await browser.mouse("down", from.x, from.y);
    await browser.mouse("move", from.x + 40, from.y + 40);
    await browser.js(`window.dispatchEvent(new Event("blur"))`);
    assert((await look(browser)).landing);
    await browser.key("Escape");
    await browser.mouse("up", from.x, from.y);
  });

  test(`${name}: a click chooses a card, and the empty board moves`, async () => {
    await open(browser, 6);
    const before = await look(browser);
    const at = await grip(browser, before.cards[1]!.name);
    await browser.mouse("move", at.x, at.y);
    await browser.mouse("down", at.x, at.y);
    await browser.mouse("up", at.x, at.y);
    assert(find(await look(browser), before.cards[1]!.name).chosen);
    // The ring is for the keyboard, and the card has the focus all the same.
    const ring = "getComputedStyle(document.activeElement).outlineStyle";
    assert.equal((await look(browser)).focus, before.cards[1]!.name);
    assert.equal(await browser.js(ring), "none");
    await browser.key("Shift");
    assert.equal(await browser.js(ring), "solid");
    await browser.mouse("down", 30, 30);
    await browser.mouse("move", 80, 50);
    await browser.mouse("move", 130, 70);
    await browser.mouse("up", 130, 70);
    const { view } = await look(browser);
    assert.deepEqual([view.x - before.view.x, view.y - before.view.y], [100, 40]);
    // The middle button moves the board from anywhere.
    const on = await grip(browser, before.cards[1]!.name);
    await browser.mouse("down", on.x, on.y, "middle");
    await browser.mouse("move", on.x - 50, on.y - 40);
    await browser.mouse("up", on.x - 50, on.y - 40, "middle");
    const after = await look(browser);
    assert.deepEqual([after.view.x - view.x, after.view.y - view.y], [-50, -40]);
    assert.deepEqual(after.cards.map(({ x, y }) => [x, y]), before.cards.map(({ x, y }) => [x, y]));
  });

  test(`${name}: the wheel zooms at the pointer, two fingers move, pinching zooms`, async () => {
    await open(browser, 20);
    const before = await look(browser);
    const card = before.cards[7]!;
    const at = await grip(browser, card.name);
    const isStill = async () => {
      await browser.js("settled()");
      // The grip is 12 pixels below the top, at any size.
      const { zoom } = (await look(browser)).view;
      const now = await browser.js<{ x: number; y: number }>(`(({ x, y, width }) =>
        ({ x: x + width / 2, y: y + ${12 / before.view.zoom} * ${zoom} }))(
        document.querySelector('[data-card="${card.name}"]').getBoundingClientRect())`);
      return Math.hypot(now.x - at.x, now.y - at.y) < 1;
    };
    await browser.wheel(at.x, at.y, { y: -120 });
    const larger = await look(browser);
    assert(larger.view.zoom > before.view.zoom * 1.15, "the wheel did not zoom");
    assert(await isStill());
    await browser.wheel(at.x, at.y, { x: 7, y: 21 });
    const further = await look(browser);
    assert.deepEqual(
      [further.view.x - larger.view.x, further.view.y - larger.view.y].map(Math.round), [-7, -21],
    );
    await browser.wheel(at.x, at.y, { x: -7, y: -21 });
    await browser.wheel(at.x, at.y, { y: 9, ctrl: true });
    const smaller = await look(browser);
    assert(smaller.view.zoom < larger.view.zoom, "pinching did not zoom");
    assert(await isStill());
  });

  test(`${name}: everything also works with the keyboard`, async () => {
    await open(browser, 40);
    const before = await look(browser);
    await browser.key("Tab");
    assert.equal((await look(browser)).focus, null);
    await browser.key("ArrowRight");
    assert.equal((await look(browser)).view.x, before.view.x - 60);
    for (const key of ["+", "+", "+", "+", "+"]) await browser.key(key);
    assert((await look(browser)).view.zoom > before.view.zoom * 2);
    await browser.key("0");
    assert.equal((await look(browser)).view.zoom, 1);

    // Through all cards: each gets the focus and can be seen.
    for (const { name } of before.cards) {
      await browser.key("Tab");
      const { focus } = await look(browser);
      assert.equal(focus, name);
      const box = await browser.js<{ x: number; y: number; right: number; bottom: number }>(
        `document.activeElement.getBoundingClientRect().toJSON()`);
      const isSeen = box.x >= 0 && box.y >= 0 && box.right <= WIDTH && box.bottom <= HEIGHT;
      assert(isSeen, `${name} is outside: ${JSON.stringify(box)}`);
      const { style, width } = await browser.js<{ style: string; width: string }>(
        `(({ outlineStyle: style, outlineWidth: width }) => ({ style, width }))(
        getComputedStyle(document.activeElement))`);
      assert(style === "solid" && width === "2px", `the focus on ${name} is not visible: ${style} ${width}`);
    }
    const last = before.cards.at(-1)!;
    await browser.key("Enter");
    assert(find(await look(browser), last.name).chosen);
    await browser.key("ArrowDown");
    await browser.key("ArrowRight", true);
    const moved = find(await look(browser), last.name);
    assert.deepEqual([moved.x - last.x, moved.y - last.y], [100, 20]);
    await browser.key("f");
    assert((await look(browser)).view.zoom < 1);
  });

  test(`${name}: with a card chosen, the wires of all others fade`, async () => {
    await open(browser, 6);
    // From the weakest to the strongest, and how many there are of each.
    const strengths = () => browser.js<Record<string, number>>(`[...document.querySelectorAll(".wires path")]
      .map((path) => [path.hasAttribute("data-on") ? "own" : "other", getComputedStyle(path).opacity].join(" "))
      .sort().reduce((all, one) => ({ ...all, [one]: (all[one] ?? 0) + 1 }), {})`);
    const before = await strengths();
    assert.deepEqual(Object.keys(before), ["other 1"]);
    const { name: card } = (await look(browser)).cards[0]!;
    const at = await grip(browser, card);
    await browser.mouse("down", at.x, at.y);
    await browser.mouse("up", at.x, at.y);
    await look(browser);
    const after = await strengths();
    assert.deepEqual(Object.keys(after), ["other 0.2", "own 1"]);
    assert.equal(after["other 0.2"]! + after["own 1"]!, before["other 1"]);
  });

  test(`${name}: below half of the real size a card shows only its name and grade, and nothing jumps`, async () => {
    await open(browser, 6, "&knobs&open");
    const [WHOLE, SIMPLE] = [0.6, 0.45];
    const { x, y } = await browser.js<{ x: number; y: number }>(`(({ x, y, width, height }) => ({ x: x + width / 2, y: y + height / 2 }))(document.querySelector(".canvas").getBoundingClientRect())`);
    const zoomTo = async (to: number) => {
      for (let tries = 0; tries < 60; tries += 1) {
        const { zoom } = (await look(browser)).view;
        if (Math.abs(zoom - to) < 0.03) return until(browser, `document.querySelector(".canvas").hasAttribute("data-simple") === ${to < 0.5}`);
        await browser.wheel(x, y, { y: zoom > to ? 4 : -4, ctrl: true });
      }
      assert(false, `never at ${to}`);
    };
    const seen = () => browser.js<{ frames: unknown; names: string[]; letters: number; shows: string[] }>(`(() => {
      const cards = [...document.querySelectorAll(".card")];
      const isSeen = (one) => { for (let at = one; at; at = at.parentElement) if (getComputedStyle(at).opacity === "0") return false; return one.checkVisibility({ visibilityProperty: true }); };
      const own = (one) => [...one.childNodes].some((node) => node.nodeType === 3 && node.data.trim());
      return {
        frames: [cards.map((one) => [one.offsetLeft, one.offsetTop, one.offsetWidth, one.offsetHeight]), [...document.querySelectorAll(".wires path")].map((one) => one.getAttribute("d"))],
        names: cards.map((one) => one.textContent),
        letters: parseFloat(getComputedStyle(cards.find((one) => one.querySelector(".grade")).querySelector(".name")).fontSize),
        shows: [...cards.find((one) => one.querySelector(".grade")).querySelectorAll("*")].filter((one) => own(one) && isSeen(one)).map((one) => one.textContent),
      };
    })()`);
    await zoomTo(WHOLE);
    const whole = await seen();
    assert(whole.shows.length > 6, String(whole.shows));
    await zoomTo(SIMPLE);
    const simple = await seen();
    assert.deepEqual([simple.frames, simple.names], [whole.frames, whole.names]);
    const { name, grade } = await browser.js<{ name: string; grade: string }>(`((card) => ({ name: card.dataset.card, grade: card.querySelector(".grade").textContent }))([...document.querySelectorAll(".card")].find((one) => one.querySelector(".grade")))`);
    assert.deepEqual(simple.shows, [name, grade]);
    assert(simple.letters >= 24 && simple.letters > 1.7 * whole.letters, `${simple.letters} after ${whole.letters}`);
    // Nobody turns what they cannot see.
    const middle = await browser.js<{ x: number; y: number }>(`(({ x, y, width, height }) => ({ x: x + width / 2, y: y + height * 0.7 }))([...document.querySelectorAll(".card")].find((one) => one.querySelector(".grade")).getBoundingClientRect())`);
    await browser.mouse("move", middle.x, middle.y);
    await look(browser);
    assert.equal(await browser.js(`document.querySelectorAll("[data-knobs]").length`), 0);
    await zoomTo(WHOLE);
    assert.deepEqual(await seen(), whole);
    // Whoever types in a value goes on with the card, and does not lose the keyboard.
    const field = `document.querySelector("[data-knobs] input[type=text]")`;
    const again = await browser.js<{ x: number; y: number }>(`(({ x, y, width, height }) => ({ x: x + width / 2, y: y + height * 0.7 }))([...document.querySelectorAll(".card")].find((one) => one.querySelector(".grade")).getBoundingClientRect())`);
    await browser.mouse("move", again.x, again.y);
    await look(browser);
    await browser.js(`(${field}.focus(), 1)`);
    await zoomTo(SIMPLE);
    assert.equal((await look(browser)).focus, name);
    assert.equal(await browser.js(`document.querySelectorAll("[data-knobs]").length`), 0);
  });

  test(`${name}: moving one of 200 cards draws only that card and its wires again`, async () => {
    await open(browser, 200);
    const { cards } = await look(browser);
    const { name } = cards[100]!;
    const wires = await browser.js<number>(`document.querySelectorAll(".wires path").length`);
    assert(wires >= 300, `only ${wires} wires`);
    const from = await grip(browser, name);
    await browser.mouse("down", from.x, from.y);
    await browser.mouse("move", from.x + 10, from.y);
    await look(browser);
    const count = () => browser.js<{ cards: number; wires: number }>("({ ...drawn })");
    const before = await count();
    const steps = 20;
    for (let i = 1; i <= steps; i += 1) {
      await browser.mouse("move", from.x + 10 + 3 * i, from.y + i);
      await browser.js("settled()");
    }
    const after = await count();
    await browser.key("Escape");
    await browser.mouse("up", from.x, from.y);
    assert(after.cards - before.cards <= steps, `${after.cards - before.cards} cards`);
    assert(after.wires - before.wires <= steps * 20, `${after.wires - before.wires} wires`);
    const view = await count();
    await browser.wheel(from.x, from.y, { x: 5, y: 9 });
    await browser.wheel(from.x, from.y, { y: -120 });
    await browser.js("settled()");
    assert.deepEqual(await count(), view, "moving the board drew cards again");
  });
}
